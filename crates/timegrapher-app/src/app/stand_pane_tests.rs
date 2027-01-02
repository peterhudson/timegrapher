use super::*;
use crate::app::e_stop::tests::wait;
use crate::app::menus::MenuCommand;
use crate::app::stand_row::tests::sim_stand;
use crate::app::tests::themed;

/// The most frames a test draws, 5 ms apart, while it waits for what the
/// pane reads or draws: 10 s at least. Counted in frames, as a busy machine
/// takes longer over each.
const READ_FRAMES: usize = 2000;

/// The texts drawn by one frame of the Stand pane, `w` by `h`, each with
/// its rect on screen and how many rows it wraps to.
fn pane_galleys(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    w: f32,
    h: f32,
) -> Vec<(String, egui::Rect, usize)> {
    let mut texts = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.stand_pane(ui));
        });
        texts = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                    t.galley.rows.len(),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

/// The texts drawn by one frame of the Stand pane, `w` by `h`.
fn pane_texts(app: &mut TimegrapherApp, ctx: &egui::Context, w: f32, h: f32) -> Vec<String> {
    let galleys = pane_galleys(app, ctx, w, h);
    galleys.into_iter().map(|(t, _, _)| t).collect()
}

/// A set-up stand, still where the card says, on the station on show:
/// the pane draws it (its pose kept as Set Up would give it).
fn still_stand(app: &mut TimegrapherApp) {
    use crate::app::stand_row::tests::two_found;
    stand_turn::tests::open_fakes(&Default::default());
    app.stands_found(two_found());
    let id = sim_stand(2);
    app.station_mut().stand = Some(id.clone());
    app.stand_motion(&id).set_lost(false);
    let here = super::position::Position::DialDown;
    app.set_position(here);
    let pose = StandPose {
        tilt_deg: -90.0,
        rotation_deg: 90.0,
    };
    app.stands.pane_pose = Some((id, here, Some(pose)));
}

/// With no servo stand on the station on show, the Stand pane is greyed
/// in the View menu, and showing it does nothing; with one, it can be
/// shown (Hugh 200's spec on #3286).
#[test]
fn the_stand_pane_is_greyed_with_no_stand() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(app.station().stand.is_none());
    assert!(app.stand_pane_off());
    assert!(!app.menu_enabled(MenuCommand::Pane(Pane::Stand)));
    app.show_pane(Pane::Stand, true);
    assert!(!pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::Stand
    ));
    app.station_mut().stand = Some(sim_stand(1));
    assert!(!app.stand_pane_off());
    assert!(app.menu_enabled(MenuCommand::Pane(Pane::Stand)));
    app.show_pane(Pane::Stand, true);
    assert!(pane_visible(&app.bench.panes_view.panes.tiles, Pane::Stand));
}

/// A stand Set Up hasn't matched yet: the pane names its station's stand
/// and where the card says the watch is and says it isn't known, with no
/// drawing, so no line about one (Hugh 211 on #3358).
/// A set-up, still stand is drawn, and the line under it reads whole,
/// wrapped to the pane where it is narrow (#3347).
#[test]
fn the_stand_pane_names_its_stand_and_position() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    app.set_position(super::position::Position::CrownUp);
    for w in [1000.0, 200.0] {
        let texts = pane_texts(&mut app, &ctx, w, 400.0);
        let station = app.station_title(app.bench.station);
        for want in [
            format!("{station}'s stand"),
            "Crown Up".to_string(),
            "Not known until Set Up".to_string(),
        ] {
            assert!(texts.contains(&want), "{want} at {w}: {texts:?}");
        }
        assert!(!texts.iter().any(|t| t == LOOKS_DIFFERENT), "{texts:?}");
    }
    still_stand(&mut app);
    for w in [1000.0, 200.0] {
        let galleys = pane_galleys(&mut app, &ctx, w, 400.0);
        let texts: Vec<_> = galleys.iter().map(|(t, _, _)| t.as_str()).collect();
        assert!(
            texts.iter().any(|t| t.starts_with("Still · rotation")),
            "{texts:?}"
        );
        let (_, rect, rows) = (galleys.iter())
            .find(|(t, _, _)| {
                t == "If the real stand doesn't look like this drawing, click Set Up."
            })
            .unwrap_or_else(|| panic!("the line whole at {w}: {texts:?}"));
        assert!(rect.width() <= w, "{rect:?} at {w}");
        if w == 200.0 {
            assert!(*rows > 1, "wrapped at 200: {rows} rows");
        }
        // Only while the station listens (Hugh 211 on #3347).
        assert!(
            !texts.iter().any(|t| t.contains("keeps recording")),
            "{texts:?}"
        );
    }
}

/// Under, the drawing leaves room for the words as last measured: in an
/// 800 × 800 pane the words sit under the drawing, the line's foot inside
/// the pane, so nothing scrolls (Vernon 391 on #3358).
#[test]
fn the_words_under_the_drawing_fit_in_the_pane() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    let galleys = pane_galleys(&mut app, &ctx, 800.0, 800.0);
    let at = |want: &str| {
        (galleys.iter())
            .find(|(t, _, _)| t.starts_with(want))
            .map(|(_, r, _)| *r)
            .unwrap_or_else(|| panic!("{want}: {galleys:?}"))
    };
    let line = at(LOOKS_DIFFERENT);
    let name = at("Dial Down");
    // Under: the words start at the pane's left, well down it.
    assert!(name.top() > 400.0, "{name:?}");
    assert!(line.bottom() <= 800.0, "{line:?}");
}

/// The words go beside the drawing or under it, whichever gives the
/// larger drawing, with no cap on its size; under, never less than 120
/// pt, the pane scrolling (Hugh 211 on #3347).
#[test]
fn the_drawing_fills_the_pane_beside_or_under_its_words() {
    let words = 200.0;
    // Wide: beside, as tall as the pane.
    assert_eq!(
        layout(Vec2::new(2000.0, 600.0), WORDS_W, words),
        Layout::Beside(600.0)
    );
    // Square: under gives 600 where beside gives 476.
    assert_eq!(
        layout(Vec2::new(800.0, 800.0), WORDS_W, words),
        Layout::Under(600.0)
    );
    // Tall: under, as wide as the pane.
    assert_eq!(
        layout(Vec2::new(500.0, 1200.0), WORDS_W, words),
        Layout::Under(500.0)
    );
    // A tie goes beside.
    assert_eq!(
        layout(Vec2::new(1124.0, 1000.0), WORDS_W, 200.0),
        Layout::Beside(800.0)
    );
    assert_eq!(
        layout(Vec2::new(800.0, 1000.0), WORDS_W, 200.0),
        Layout::Under(800.0)
    );
    // No cap: well past the old 360 pt in a 1200 pt pane.
    assert_eq!(
        layout(Vec2::new(1200.0, 1200.0), WORDS_W, words),
        Layout::Under(1000.0)
    );
    assert_eq!(
        layout(Vec2::new(1800.0, 1200.0), WORDS_W, words),
        Layout::Beside(1200.0)
    );
    // Too small for either, the pane scrolling: a short, wide pane keeps
    // its words in view beside a 120 pt drawing (Walter 281 on #3358);
    // a narrow one puts them under it.
    assert_eq!(
        layout(Vec2::new(2000.0, 100.0), WORDS_W, words),
        Layout::Beside(120.0)
    );
    assert_eq!(
        layout(Vec2::new(300.0, 200.0), WORDS_W, words),
        Layout::Under(120.0)
    );
    // An open Details wider than the words column (#3342): the drawing
    // beside it gives way, so the column stays in the pane; a narrower
    // one still takes the words' column.
    assert_eq!(
        layout(Vec2::new(800.0, 500.0), WORDS_W, words),
        Layout::Beside(476.0)
    );
    assert_eq!(
        layout(Vec2::new(800.0, 500.0), 450.0, words),
        Layout::Beside(326.0)
    );
    assert_eq!(
        layout(Vec2::new(800.0, 500.0), 100.0, words),
        Layout::Beside(476.0)
    );
}

/// Set Up… in the pane's toolbar opens Set Up over Settings at Stations, where Set
/// Up is drawn, so it stays open the next frame (Walter 254 on #3290).
#[test]
fn the_panes_set_up_opens_set_up() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.stands_found(crate::app::stand_row::tests::two_found());
    app.station_mut().stand = Some(sim_stand(1));
    let screen = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1000.0, 400.0),
        )),
        ..Default::default()
    };
    let mut events = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            events: std::mem::take(&mut events),
            ..screen()
        };
        let out = ctx.run(input, |ctx| show(&mut app, ctx));
        if app.stands.setup.is_none() {
            let at = (out.shapes.iter())
                .find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Set Up…" => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("Set Up… drawn");
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
        }
    }
    assert!(app.stands.setup.is_some(), "Set Up opened");
    assert_eq!(
        app.settings_tab,
        Some(crate::settings_window::Tab::Stations)
    );
}

/// Card B's line under the name says the stand holds the watch only once
/// Set Up has matched the stand: a paired stand not set up has turned
/// nothing (Walter 254 on #3290).
#[test]
fn only_a_set_up_stand_holds_the_watch() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands_found(crate::app::stand_row::tests::two_found());
    app.station_mut().stand = Some(sim_stand(1));
    assert_eq!(app.position_sub_line(), None);
    app.station_mut().stand = Some(sim_stand(2));
    // Known once turned there this run (Vernon 360).
    app.stand_motion(&sim_stand(2)).set_lost(false);
    assert_eq!(
        app.position_sub_line().as_deref(),
        Some(super::position_card::HELD_LINE)
    );
}

/// A stand the ports don't list, set up or not: the pane says "Not
/// connected" and draws nothing, Set Up… greyed with its hover, and the
/// card has no line (Hugh 200, Walter 254 on #3290).
#[test]
fn an_unplugged_stand_says_not_connected() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands.connected = Some(Vec::new());
    app.station_mut().stand = Some(sim_stand(2));
    assert_eq!(
        app.stand_doing(),
        Some(super::position_card::StandDoing::NotConnected)
    );
    assert_eq!(app.position_sub_line(), None);
    let texts = pane_texts(&mut app, &ctx, 1000.0, 400.0);
    assert!(texts.iter().any(|t| t == "Not connected"), "{texts:?}");
    for gone in [NOT_KNOWN, "Turning"] {
        assert!(!texts.iter().any(|t| t == gone), "{gone}: {texts:?}");
    }
    assert!(!texts.iter().any(|t| t.starts_with("Still")), "{texts:?}");
    assert_eq!(
        app.set_up_refused(app.bench.station).as_deref(),
        Some("Pick a stand that is connected")
    );
}

/// At launch, with Settings never opened, a connected stand that was set
/// up is listed on the window's first frame, so Set Up… isn't refused as
/// not connected (Walter 254); nothing has turned it yet this run, so
/// where it is isn't known and nothing is drawn (Vernon 360 on #3290).
#[test]
fn a_connected_stand_is_listed_at_launch_and_not_yet_known() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    stand_turn::tests::open_fakes(&Default::default());
    app.station_mut().stand = Some(sim_stand(2));
    app.stands.lister = |ids| {
        (ids.iter())
            .map(|id| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand B".into(),
                detail: String::new(),
                set_up: true,
            })
            .collect()
    };
    assert!(app.stands.connected.is_none());
    let _ = ctx.run(crate::app::tests::screen(), |ctx| app.panels(ctx));
    assert!(app.found_stand(&sim_stand(2)).is_some());
    assert_eq!(
        app.stand_doing(),
        Some(super::position_card::StandDoing::NotKnown)
    );
    assert_eq!(app.set_up_refused(app.bench.station), None);
    let texts = pane_texts(&mut app, &ctx, 1000.0, 400.0);
    assert!(
        texts.iter().any(|t| t == "Not known until it turns"),
        "{texts:?}"
    );
    assert!(texts.iter().any(|t| t == "Not known"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Dial Up"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == NOT_KNOWN), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Still")), "{texts:?}");
}

/// Held by the E-STOP: the card's line and the pane's state say so
/// (#3285). The pane has no red button, held or not: Esc and the card's
/// button are the E-STOP (Hugh 211 on #3347).
#[test]
fn the_e_stop_is_said_on_the_card_and_in_the_pane() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    let red = [
        super::position_card::STOP_BUTTON,
        super::e_stop::HELD_BUTTON,
    ];
    let texts = pane_texts(&mut app, &ctx, 1000.0, 400.0);
    assert!(texts.iter().any(|t| t == "Dial Up"), "{texts:?}");
    assert!(
        !texts.iter().any(|t| red.contains(&t.as_str())),
        "{texts:?}"
    );
    app.e_stop();
    assert_eq!(
        app.stand_doing(),
        Some(super::position_card::StandDoing::EStopped)
    );
    assert_eq!(app.position_sub_line().as_deref(), Some("Held by E-STOP"));
    let texts = pane_texts(&mut app, &ctx, 1000.0, 400.0);
    assert!(texts.iter().any(|t| t == "Held by E-STOP"), "{texts:?}");
    assert!(
        !texts.iter().any(|t| red.contains(&t.as_str())),
        "{texts:?}"
    );
}

/// A stand the E-STOP holds isn't moved by Set Up, or any other stand
/// move, until All Clear: Set Up… is greyed, saying why (#3293).
#[test]
fn set_up_is_refused_while_the_e_stop_holds_the_stand() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands_found(crate::app::stand_row::tests::two_found());
    app.station_mut().stand = Some(sim_stand(2));
    let i = app.bench.station;
    assert_eq!(app.set_up_refused(i), None);
    app.e_stop();
    let held = Some("Held by E-STOP: All Clear first");
    assert_eq!(app.set_up_refused(i).as_deref(), held);
    assert_eq!(app.stand_move_refused(i).as_deref(), held);
    let ctx = themed();
    app.set_up_stand(&ctx, i);
    assert!(app.stands.setup.is_none(), "Set Up didn't open");
}

/// The pane's pose is kept for its stand: two stations, each with its
/// own stand, the same position on show, and the second station shown,
/// the pane reads the second stand's pose, not the first's (Vernon 360
/// on #3290).
#[test]
fn the_panes_pose_follows_the_stand_on_show() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.station_mut().stand = Some(sim_stand(1));
    let here = super::position::Position::CrownUp;
    app.set_position(here);
    let first = StandPose {
        tilt_deg: 90.0,
        rotation_deg: 0.0,
    };
    app.stands.pane_pose = Some((sim_stand(1), here, Some(first)));
    assert_eq!(app.stand_pane_pose(), Some(first), "kept for its stand");
    app.show_bench(1);
    app.station_mut().stand = Some(sim_stand(2));
    app.set_position(here);
    // Stand B has no Set Up kept here, so no pose of its own.
    assert_eq!(app.stand_pane_pose(), None);
}

/// The bar's frame with the pointer `at`, tooltips at once: what it
/// painted, and where the Analysis group's name is.
fn bar_frame(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> (String, Option<egui::Rect>) {
    let mut out = None;
    for e in [events, Vec::new()] {
        let input = egui::RawInput {
            events: e,
            ..crate::app::tests::screen()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    let analysis = out.shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == "Analysis" => {
            Some(t.galley.rect.translate(t.pos.to_vec2()))
        }
        _ => None,
    });
    (crate::app::tests::painted_text(&out), analysis)
}

/// Where the icon whose hover starts `tip` sits on the bar, found by
/// resting the pointer along the core group, left of Analysis.
fn icon_at(app: &mut TimegrapherApp, ctx: &egui::Context, tip: &str) -> Option<egui::Pos2> {
    let (_, analysis) = bar_frame(app, ctx, Vec::new());
    let analysis = analysis.expect("the Analysis group's name");
    let y = analysis.center().y;
    (0..200).step_by(2).find_map(|dx| {
        let at = egui::pos2(analysis.left() - dx as f32, y);
        let (text, _) = bar_frame(app, ctx, vec![egui::Event::PointerMoved(at)]);
        text.lines().any(|l| l.starts_with(tip)).then_some(at)
    })
}

/// The Stand icon sits after Scope and Notes in the bar's first group (#3336).
/// With no servo stand on the station on show it is greyed, its hover
/// "Only for a station with a servo stand", and a click opens nothing;
/// with one it shows and hides the pane like the other icons. View >
/// Stand does the same, greyed alike. A pane left showing when its
/// stand is unpaired can still be hidden from its icon.
#[test]
fn the_stand_icon_toggles_the_pane_and_greys_with_no_servo_stand() {
    let core = crate::app::pane_groups()[0].2;
    let notes = Pane::Notes;
    assert_eq!(
        core,
        [Pane::Strip, Pane::Sound, Pane::Scope, notes, Pane::Stand]
    );
    let ctx = themed();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let shown = |app: &TimegrapherApp| pane_visible(&app.bench.panes_view.panes.tiles, Pane::Stand);
    let click = |app: &mut TimegrapherApp, at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        bar_frame(
            app,
            &ctx,
            vec![egui::Event::PointerMoved(at), button(true), button(false)],
        );
    };
    let scope = icon_at(&mut app, &ctx, &format!("{}: ", Pane::Scope.title())).expect("Scope");
    // No servo stand: greyed, with the hover saying why.
    let off = icon_at(&mut app, &ctx, PANE_OFF).expect("the greyed Stand icon");
    assert!(off.x > scope.x, "after Scope: {off:?} {scope:?}");
    click(&mut app, off);
    assert!(!shown(&app), "a greyed icon opens nothing");
    let stand = MenuCommand::Pane(Pane::Stand);
    assert!(!app.menu_enabled(stand), "greyed in View too");
    // A servo stand: the icon shows and hides the pane.
    app.station_mut().stand = Some(sim_stand(1));
    let tip = format!("{}: {}", Pane::Stand.title(), Pane::Stand.hint());
    let on = icon_at(&mut app, &ctx, &tip).expect("Stand");
    // The same icon, in the same place, greyed or not: the bar never
    // moves (the greyed one alone has no interact radius round it).
    let (text, _) = bar_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(off)]);
    assert!(text.lines().any(|l| l == tip), "{text}");
    click(&mut app, on);
    assert!(shown(&app));
    assert!(app.menu_checked(stand));
    click(&mut app, on);
    assert!(!shown(&app));
    app.run_menu_command(&ctx, stand);
    assert!(shown(&app), "View > Stand opens it too");
    // Its stand unpaired while it shows: the icon still hides it, and
    // greys once it is hidden (Hugh 211 on #3345).
    app.station_mut().stand = None;
    // Away for a moment first: egui shows no tooltip until the pointer
    // has moved since the last click.
    let away = egui::pos2(on.x, 400.0);
    let look_away = |app: &mut TimegrapherApp| {
        for _ in 0..5 {
            bar_frame(app, &ctx, vec![egui::Event::PointerMoved(away)]);
        }
    };
    look_away(&mut app);
    let (text, _) = bar_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(on)]);
    assert!(text.lines().any(|l| l == tip), "{text}");
    // View > Stand alike: live and ticked while the pane shows.
    assert!(app.menu_enabled(stand) && app.menu_checked(stand));
    click(&mut app, on);
    assert!(!shown(&app), "an icon shown on can turn its pane off");
    assert!(!app.menu_enabled(stand), "greyed once hidden");
    // And View > Stand can hide it the same way.
    app.station_mut().stand = Some(sim_stand(1));
    app.run_menu_command(&ctx, stand);
    app.station_mut().stand = None;
    assert!(shown(&app) && app.menu_enabled(stand));
    app.run_menu_command(&ctx, stand);
    assert!(!shown(&app), "View > Stand hides it too");
    assert!(!app.menu_enabled(stand));
    look_away(&mut app);
    let (text, _) = bar_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(off)]);
    assert!(text.lines().any(|l| l == PANE_OFF), "{text}");
}

/// A Details read in place of opening a controller.
pub(super) type ReadDetails = fn(&StandId) -> Result<Details, String>;

thread_local! {
    /// How a Details read with no stand held open answers in these
    /// tests, in place of opening a controller; None opens one.
    pub(super) static DETAILS: std::cell::RefCell<Option<ReadDetails>> =
        const { std::cell::RefCell::new(None) };
    /// How many such reads were made.
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn sim_read(_: &StandId) -> Result<Details, String> {
    READS.with(|r| r.set(r.get() + 1));
    Ok(timegrapher_core::stand::bench::sim_details())
}

fn reads() -> usize {
    READS.with(std::cell::Cell::get)
}

/// The pane as its dock shows it: its toolbar, then the pane.
fn show(app: &mut TimegrapherApp, ctx: &egui::Context) {
    egui::CentralPanel::default().show(ctx, |ui| {
        app.stand_tools(ui, TITLE);
        app.stand_pane(ui);
    });
}

/// One frame of the pane with its toolbar, 1000 by 700, with `events`:
/// its texts and its output.
fn frame(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> (Vec<(String, egui::Pos2)>, egui::FullOutput) {
    frame_at(app, ctx, None, events)
}

/// [`frame`] at egui time `time`.
fn frame_at(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    time: Option<f64>,
    events: Vec<egui::Event>,
) -> (Vec<(String, egui::Pos2)>, egui::FullOutput) {
    let input = egui::RawInput {
        time,
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1000.0, 700.0),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| show(app, ctx));
    let texts = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.visual_bounding_rect().center(),
            )),
            _ => None,
        })
        .collect();
    (texts, out)
}

/// A click on the toolbar's control `key` as drawn last frame; on
/// Details, the "i" pinned left of the "?".
fn click(ctx: &egui::Context, key: &str) -> Vec<egui::Event> {
    let drawn = theme::tools_drawn_at(ctx);
    let named = format!("{TITLE}/{key}");
    let at = match key {
        "Details" => egui::pos2(958.0, 20.0),
        _ => (drawn.iter().find(|t| t.0 == named))
            .unwrap_or_else(|| panic!("{key} drawn: {drawn:?}"))
            .1
            .center(),
    };
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(at), button(true), button(false)]
}

fn has(texts: &[(String, egui::Pos2)], what: &str) -> bool {
    texts.iter().any(|t| t.0 == what)
}

/// Details (#3342): off by default, it reads nothing; turned on by the
/// toolbar's "i" (#3510), it reads once, shows both servos side by side
/// with every value core reads, and is kept on in the settings; frames
/// after read nothing more before the interval; off again, nothing is
/// read.
#[test]
fn details_read_only_when_opened_and_stay_open() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    let before = reads();
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    assert!(!has(&texts, SHOULD_BE), "{texts:?}");
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before, "nothing read while off");
    let events = click(&ctx, "Details");
    frame(&mut app, &ctx, events);
    assert!(app.stands.details_open);
    assert!(app.settings().stand_details_open, "kept in the settings");
    let mut texts = Vec::new();
    for _ in 0..3 {
        texts = frame(&mut app, &ctx, Vec::new()).0;
    }
    assert_eq!(reads(), before + 1, "read once as it opened");
    let read = timegrapher_core::stand::bench::sim_details();
    let servo = &read.read().servos()[0];
    for want in [
        "Should be",
        "Reads",
        "Limits",
        "Voltage",
        "Temperature",
        "Load",
        "Current",
    ] {
        assert!(has(&texts, want), "{want}: {texts:?}");
    }
    for (_, value) in servo.facts() {
        assert!(has(&texts, &value), "{value}: {texts:?}");
    }
    // Each servo in its role's column, Rotation first: its angle as read
    // and its limits (Vernon 395 on #3364).
    let x = |what: &str| {
        (texts.iter().find(|t| t.0 == what))
            .unwrap_or_else(|| panic!("{what}: {texts:?}"))
            .1
            .x
    };
    assert!(x("Rotation") < x("Tilt"), "{texts:?}");
    for s in read.read().servos() {
        let head = match s.role() {
            Some("rotation") => "Rotation",
            Some("tilt") => "Tilt",
            other => panic!("a simulated servo in no role: {other:?}"),
        };
        for want in [s.reads(), s.limits().expect("set up")] {
            let at = (texts.iter().filter(|t| t.0 == want)).any(|t| (t.1.x - x(head)).abs() < 80.0);
            assert!(at, "{want} under {head}: {texts:?}");
        }
    }
    assert!(has(&texts, "−90°") && has(&texts, "−163.75° to +186.25°"));
    // Below the last value, scrolled to.
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0.0, -200.0),
        modifiers: Default::default(),
    };
    let over = egui::Event::PointerMoved(egui::pos2(200.0, 400.0));
    let mut texts = frame(&mut app, &ctx, vec![over, wheel]).0;
    for _ in 0..30 {
        texts = frame(&mut app, &ctx, Vec::new()).0;
    }
    assert!(
        texts
            .iter()
            .any(|t| t.0.starts_with("Controller sim:1 · read at ")),
        "{texts:?}"
    );
    let events = click(&ctx, "Details");
    frame(&mut app, &ctx, events);
    assert!(!app.stands.details_open);
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 1, "nothing read once off");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A turn's end reads again while Details shows; Copy Details copies
/// core's text, the software line first, and reads Copied (#3342).
#[test]
fn details_read_again_after_a_turn_and_copy_cores_text() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let id = sim_stand(1);
    app.station_mut().stand = Some(id.clone());
    app.stands.details_open = true;
    let before = reads();
    for _ in 0..2 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 1, "read as the pane opened with it open");
    let motion = app.stand_motion(&id);
    motion
        .moving
        .store(true, std::sync::atomic::Ordering::Relaxed);
    frame(&mut app, &ctx, Vec::new());
    assert_eq!(reads(), before + 1, "nothing read while it turns");
    motion
        .moving
        .store(false, std::sync::atomic::Ordering::Relaxed);
    for _ in 0..2 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 2, "read as the turn ended");
    let events = click(&ctx, COPY_DETAILS);
    let (texts, out) = frame(&mut app, &ctx, events);
    let copied: Vec<String> = (out.platform_output.commands.iter())
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    let want = (timegrapher_core::stand::bench::sim_details())
        .text(&timegrapher_core::text_report::software());
    assert_eq!(copied, vec![want]);
    let texts = if has(&texts, COPIED) {
        texts
    } else {
        frame(&mut app, &ctx, Vec::new()).0
    };
    assert!(has(&texts, COPIED), "{texts:?}");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A stand a test holds open is read by the test's own thread, never
/// opened twice (#3342).
#[test]
fn details_of_a_held_stand_come_from_its_thread() {
    struct Held;
    impl stand_turn::Drive for Held {
        fn turn(&mut self, _: timegrapher_core::stop::Stop) -> Result<(), String> {
            Ok(())
        }
        fn reading_starts(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn reading_ends(&mut self) -> Option<timegrapher_core::stand::note::Fault> {
            None
        }
        fn confirmed(&self) -> bool {
            true
        }
        fn pose(&mut self) -> Result<StandPose, String> {
            Err("no pose".into())
        }
        fn confirm(&mut self) {}
        fn details(&mut self) -> Result<Details, String> {
            Ok(timegrapher_core::stand::bench::sim_details())
        }
    }
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    app.bench.test.stand = Some(stand_turn::TestStand::with(
        stop,
        Default::default(),
        || Ok(Box::new(Held)),
    ));
    app.stands.details_open = true;
    let before = reads();
    let mut texts = Vec::new();
    for _ in 0..READ_FRAMES {
        texts = frame(&mut app, &ctx, Vec::new()).0;
        if has(&texts, "Voltage") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(has(&texts, "Voltage"), "{texts:?}");
    assert_eq!(reads(), before, "not opened again");
    app.bench.test.stand = None;
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Should be is the app's pose for each servo's own role, in that role's
/// column (#3342, Vernon 395 on #3364).
#[test]
fn details_say_what_each_servo_should_be_at_the_pose() {
    let read = timegrapher_core::stand::bench::sim_details();
    let pose = StandPose {
        rotation_deg: -45.0,
        tilt_deg: 30.0,
    };
    let cols = Column::all(&read, Some(pose));
    let ctx = themed();
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        let mut lit = Lit::default();
        egui::CentralPanel::default().show(ctx, |ui| details_grid(ui, &cols, &mut lit));
    });
    let texts: Vec<(String, egui::Pos2)> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.visual_bounding_rect().center(),
            )),
            _ => None,
        })
        .collect();
    let at = |what: &str| {
        (texts.iter().find(|t| t.0 == what))
            .unwrap_or_else(|| panic!("{what}: {texts:?}"))
            .1
    };
    let (rotation, tilt) = (at("Rotation"), at("Tilt"));
    assert!(rotation.x < tilt.x, "{texts:?}");
    let should = at(SHOULD_BE).y;
    for (want, head) in [("−45°", rotation), ("+30°", tilt)] {
        let p = at(want);
        assert!((p.x - head.x).abs() < 80.0, "{want}: {texts:?}");
        assert!((p.y - should).abs() < 2.0, "{want} on Should be: {texts:?}");
    }
}

/// While the stand of a cycled Power Reserve run turns, Should be is the
/// angles it is turning to, not those of the position it leaves, which
/// the run names until it arrives; Not known before it is known where it
/// goes (Norm 262 on #3567).
#[test]
fn should_be_is_where_a_cycled_run_turns_to() {
    use super::position::Position;
    use timegrapher_core::power_reserve::cycle::Cycle;
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    app.stands.details_open = true;
    let (from, to) = (Position::DialUp, Position::DialDown);
    let mut t = crate::reserve::Test::new(from, true, String::new(), 0.0);
    t.cycle = Cycle::start(&[from.core(), to.core()], 10.0, 600.0, 0.0);
    app.bench.test.reserve = Some(t);
    let id = app.station().stand.clone().unwrap();
    let motion = app.stand_motion(&id);
    // Each position's angles as Set Up would give them.
    let kept = |app: &mut TimegrapherApp, p, deg| {
        let pose = StandPose {
            tilt_deg: deg,
            rotation_deg: deg + 1.0,
        };
        app.stands.pane_pose = Some((id.clone(), p, Some(pose)));
    };
    let shows = |app: &mut TimegrapherApp, what: [&str; 2]| {
        frame(app, &ctx, Vec::new());
        let (texts, _) = frame(app, &ctx, Vec::new());
        assert!(what.iter().all(|w| has(&texts, w)), "{what:?}: {texts:?}");
    };
    kept(&mut app, from, 50.0);
    shows(&mut app, ["+50°", "+51°"]);
    motion.starts(Some(&to.core().into()));
    assert_eq!(app.shown_position(), from, "the run's, until it arrives");
    kept(&mut app, to, 70.0);
    shows(&mut app, ["+70°", "+71°"]);
    motion.starts(None);
    shows(&mut app, [SHOULD_BE, "Not known"]);
    app.bench.test.reserve = None;
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A read asked of a stand's holder that lets it go before the pane takes
/// the answer (a card turn ends, a test ends) is made alone instead, never
/// shown as a failure (Vernon 395's probe on #3364).
#[test]
fn details_asked_of_a_holder_that_lets_go_are_read_alone() {
    struct Slow(mpsc::Receiver<()>);
    impl stand_turn::Drive for Slow {
        fn turn(&mut self, _: timegrapher_core::stop::Stop) -> Result<(), String> {
            Ok(())
        }
        fn reading_starts(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn reading_ends(&mut self) -> Option<timegrapher_core::stand::note::Fault> {
            None
        }
        fn confirmed(&self) -> bool {
            true
        }
        fn pose(&mut self) -> Result<StandPose, String> {
            Err("no pose".into())
        }
        fn confirm(&mut self) {}
        fn details(&mut self) -> Result<Details, String> {
            // A serial read takes time: this one until the test says so.
            let _ = self.0.recv();
            Ok(timegrapher_core::stand::bench::sim_details())
        }
    }
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (say, go) = mpsc::channel();
    app.bench.test.stand = Some(stand_turn::TestStand::with(
        stop,
        Default::default(),
        move || Ok(Box::new(Slow(go))),
    ));
    app.stands.details_open = true;
    let before = reads();
    frame(&mut app, &ctx, Vec::new());
    say.send(()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.bench.test.stand = None;
    let mut texts = Vec::new();
    for _ in 0..READ_FRAMES {
        texts = frame(&mut app, &ctx, Vec::new()).0;
        if has(&texts, "Voltage") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // A second read alone would start in one of these.
    for _ in 0..5 {
        texts = frame(&mut app, &ctx, Vec::new()).0;
    }
    assert!(has(&texts, "Voltage"), "{texts:?}");
    assert!(
        !texts.iter().any(|t| t.0.starts_with("Couldn't read")),
        "{texts:?}"
    );
    assert_eq!(reads(), before + 1, "read alone once");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// While Set Up holds the stand's controller, or Find Stands every
/// controller, Details start no read, neither at the interval, as a turn
/// ends nor as they are turned on: it would open a port twice (#3342,
/// Vernon 395 on #3364, Vernon 415 on #3567).
#[test]
fn details_read_nothing_while_set_up_holds_the_controller() {
    use crate::app::{stand_find::Finds, stand_setup::StandSetup};
    let set_up = |a: &mut TimegrapherApp, on: bool| {
        a.stands.setup = on.then(|| StandSetup::opening("Set Up"));
    };
    let find = |a: &mut TimegrapherApp, on: bool| {
        a.stands.find = if on { Finds::held() } else { Finds::default() };
    };
    read_nothing_while(set_up);
    read_nothing_while(find);
}

/// Details read nothing while `held` holds the controllers, and once when
/// it lets them go.
fn read_nothing_while(held: impl Fn(&mut TimegrapherApp, bool)) {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let id = sim_stand(1);
    app.station_mut().stand = Some(id.clone());
    app.stands.details_open = true;
    let mut texts = Vec::new();
    for _ in 0..3 {
        texts = frame(&mut app, &ctx, Vec::new()).0;
    }
    assert!(has(&texts, "Voltage"), "{texts:?}");
    held(&mut app, true);
    let before = reads();
    // Off and on again, the interval, then a turn's end.
    for _ in 0..2 {
        let events = click(&ctx, "Details");
        frame(&mut app, &ctx, events);
    }
    assert!(app.stands.details_open);
    frame_at(&mut app, &ctx, Some(100.0), Vec::new());
    let motion = app.stand_motion(&id);
    motion
        .moving
        .store(true, std::sync::atomic::Ordering::Relaxed);
    frame(&mut app, &ctx, Vec::new());
    motion
        .moving
        .store(false, std::sync::atomic::Ordering::Relaxed);
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before, "nothing read while it is held");
    assert!(app.stands.details.reading.is_none(), "nor asked");
    // Let go, the read that was due is made.
    held(&mut app, false);
    frame(&mut app, &ctx, Vec::new());
    assert_eq!(reads(), before + 1, "read once let go");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// What was read of one stand is never shown under another's name once
/// that one is on show, nor is an answer that comes after (Vernon 415 on
/// #3567): here while Set Up is open, so the other isn't read either.
#[test]
fn one_stands_answer_is_not_shown_under_anothers_name() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    app.stands.details_open = true;
    for _ in 0..2 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert!(app.stands.details.got.is_some());
    let (tx, rx) = mpsc::channel();
    app.stands.details.reading = Some(Reading::Own(rx));
    app.station_mut().stand = Some(sim_stand(2));
    app.stands.setup = Some(crate::app::stand_setup::StandSetup::opening("Set Up"));
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    assert!(!has(&texts, "Voltage"), "{texts:?}");
    let read = timegrapher_core::stand::bench::sim_details();
    tx.send(Ok(read)).unwrap();
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    assert!(app.stands.details.reading.is_none(), "come");
    assert!(!has(&texts, "Voltage"), "{texts:?}");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// While the thread that held a stand is still letting it go, its port
/// is open: Details wait, then read it alone (Vernon 415 on #3567).
#[test]
fn details_wait_for_a_stand_still_being_let_go() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    let (go, gone) = std::sync::mpsc::channel::<()>();
    let mut stand =
        stand_turn::TestStand::with(Default::default(), Default::default(), move || {
            let _ = gone.recv();
            Err("let go while opening".into())
        });
    stand.let_go();
    app.bench.test.stand = Some(stand);
    app.stands.details_open = true;
    let before = reads();
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before, "its port is still open");
    go.send(()).unwrap();
    while app.bench.test.stand.as_ref().unwrap().closing() {
        std::thread::sleep(Duration::from_millis(1));
    }
    frame(&mut app, &ctx, Vec::new());
    assert_eq!(reads(), before + 1, "read once it is closed");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// On a take's own tab, the stand is Station 1's, which that station's
/// bench may hold open; on a later station's tab, its own bench may:
/// Details are asked of the thread that holds it, its port never opened
/// twice (Vernon 415 on #3567).
#[test]
fn details_are_asked_of_whichever_bench_holds_the_stand() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let asked = |app: &mut TimegrapherApp| {
        app.stands.details = Default::default();
        app.stands.details_open = true;
        let before = reads();
        frame(app, &ctx, Vec::new());
        // Its thread may have answered within the frame.
        let d = &app.stands.details;
        let asked = matches!(d.reading, Some(Reading::Asked)) || d.got.is_some();
        assert!(asked && reads() == before, "station {}", app.bench.station);
    };
    turning_stand(&mut app);
    let tab = app.add_take_bench(std::path::Path::new("a.wav"));
    app.show_bench(tab);
    assert!(app.bench.test.stand.is_none(), "held by the other bench");
    asked(&mut app);
    app.show_bench(0);
    app.bench.test.stand = None;
    app.add_station();
    let second = app.add_bench(1).unwrap();
    app.show_bench(second);
    turning_stand(&mut app);
    asked(&mut app);
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A read that failed as a turn began isn't shown: the turn's own reads
/// follow. Still, it is (Vernon 415 on #3567).
#[test]
fn a_read_that_fails_as_a_turn_begins_is_not_shown() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    for turning in [true, false] {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        still_stand(&mut app);
        app.stands.details_open = true;
        for _ in 0..2 {
            frame(&mut app, &ctx, Vec::new());
        }
        let (tx, rx) = mpsc::channel();
        tx.send(Err("no answer".into())).unwrap();
        app.stands.details.reading = Some(Reading::Own(rx));
        if turning {
            let id = app.station().stand.clone().unwrap();
            app.stand_motion(&id).starts(None);
        }
        let (texts, _) = frame(&mut app, &ctx, Vec::new());
        let failed = (texts.iter()).any(|t| t.0.starts_with("Couldn't read"));
        assert_eq!(failed, !turning, "{texts:?}");
        assert_eq!(has(&texts, "Voltage"), turning, "{texts:?}");
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Details turned off and on again light nothing: what changed while they
/// were off isn't changing now (Vernon 415 on #3567).
#[test]
fn details_turned_on_again_light_nothing() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    app.stands.details_open = true;
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    let events = click(&ctx, "Details");
    frame(&mut app, &ctx, events);
    assert!(!app.stands.details_open);
    // Every value kept is another than the next read's.
    let was = &mut app.stands.details.lit.0;
    assert!(!was.is_empty());
    was.values_mut().for_each(|v| v.0.push('!'));
    let events = click(&ctx, "Details");
    let mut out = frame(&mut app, &ctx, events).1;
    assert!(app.stands.details_open);
    for _ in 0..3 {
        assert_eq!(lit_plates(&ctx, &out), 0);
        out = frame(&mut app, &ctx, Vec::new()).1;
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Details, On Drawing and Read Every come back at launch as they were
/// left (#3342, #3510, Vernon 395 on #3364); a settings file without them
/// opens with Details off, beside the drawing, read every 5 s.
#[test]
fn the_panes_choices_are_restored_at_launch() {
    for (open, over, every) in [
        (true, false, ReadEvery::AfterTurns),
        (false, true, ReadEvery::OneMinute),
    ] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.stands.details_open = open;
        app.stands.details_on_drawing = over;
        app.stands.read_every = every;
        let json = serde_json::to_string(&app.settings()).unwrap();
        let mut back = TimegrapherApp::with_devices(Vec::new(), None);
        back.stands.details_open = !open;
        back.apply_settings(serde_json::from_str(&json).unwrap());
        assert_eq!(back.stands.details_open, open);
        assert_eq!(back.stands.details_on_drawing, over);
        assert_eq!(back.stands.read_every, every);
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.apply_settings(serde_json::from_str("{}").unwrap());
    assert!(!app.stands.details_open && !app.stands.details_on_drawing);
    assert_eq!(app.stands.read_every.words(), "5 s");
}

/// A stand whose holder waits for the person to say it matches its
/// drawing still reads its Details (#3342, Vernon 395 on #3364).
#[test]
fn details_of_a_stand_waiting_to_be_confirmed_are_read() {
    struct Waiting;
    impl stand_turn::Drive for Waiting {
        fn turn(&mut self, _: timegrapher_core::stop::Stop) -> Result<(), String> {
            Ok(())
        }
        fn reading_starts(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn reading_ends(&mut self) -> Option<timegrapher_core::stand::note::Fault> {
            None
        }
        fn confirmed(&self) -> bool {
            false
        }
        fn pose(&mut self) -> Result<StandPose, String> {
            // It asks the person about this pose, and waits.
            Ok(StandPose {
                rotation_deg: 0.0,
                tilt_deg: 0.0,
            })
        }
        fn confirm(&mut self) {}
        fn details(&mut self) -> Result<Details, String> {
            Ok(timegrapher_core::stand::bench::sim_details())
        }
    }
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    app.bench.test.stand = Some(stand_turn::TestStand::with(
        stop,
        Default::default(),
        || Ok(Box::new(Waiting)),
    ));
    app.stands.details_open = true;
    let before = reads();
    let mut texts = Vec::new();
    for _ in 0..READ_FRAMES {
        texts = frame(&mut app, &ctx, Vec::new()).0;
        if has(&texts, "Voltage") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(has(&texts, "Voltage"), "{texts:?}");
    assert_eq!(reads(), before, "read by its thread while it waits");
    app.bench.test.stand = None;
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// While the station listens, the line says the take goes on: Set Up
/// holds only the stand (#3348; Hugh 211's spec on #3347, item 3).
#[test]
fn the_line_says_the_take_keeps_recording_while_listening() {
    let ctx = themed();
    let (mut app, _gone) = crate::app::e_stop::tests::listening("stand-pane-recording");
    still_stand(&mut app);
    assert!(app.station_listening(app.bench.station));
    let texts = pane_texts(&mut app, &ctx, 1000.0, 400.0);
    let whole = format!("{LOOKS_DIFFERENT} {KEEPS_RECORDING}");
    assert_eq!(
        whole,
        "If the real stand doesn't look like this drawing, click Set Up. The take keeps recording."
    );
    assert!(texts.contains(&whole), "{texts:?}");
}

/// #3384 (Walter 293): a turn that starts and ends while the pane isn't
/// drawn (another pane shown in its dock) is read after once the pane
/// shows again, so "Reads" never comes from before the turn; once only.
#[test]
fn details_read_after_a_turn_made_while_the_pane_was_hidden() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let id = sim_stand(1);
    app.station_mut().stand = Some(id.clone());
    app.stands.details_open = true;
    let before = reads();
    for _ in 0..2 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 1, "read as the pane opened with it open");
    // The pane hidden: no frame draws it while the stand turns and arrives.
    let motion = app.stand_motion(&id);
    motion
        .moving
        .store(true, std::sync::atomic::Ordering::Relaxed);
    motion.ended(true);
    for _ in 0..2 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 2, "read again as it shows");
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 2, "once");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Vernon 404 on #3386: with the pane hidden, a turn ends and the next
/// starts. The pane shown while that one runs doesn't read until it ends
/// (a read mid-turn would be of neither pose), then reads once.
#[test]
fn details_wait_for_a_turn_running_as_the_pane_shows_again() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let id = sim_stand(1);
    app.station_mut().stand = Some(id.clone());
    app.stands.details_open = true;
    let before = reads();
    for _ in 0..2 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 1, "read as the pane opened with it open");
    // Hidden: one turn ends and the next starts, no frame drawn.
    let motion = app.stand_motion(&id);
    let moving = |on: bool| (motion.moving).store(on, std::sync::atomic::Ordering::Relaxed);
    moving(true);
    motion.ended(true);
    moving(true);
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 1, "not while it turns");
    motion.ended(true);
    for _ in 0..2 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 2, "read once it ends");
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    assert_eq!(reads(), before + 2, "once");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Still, Details reads at the interval picked, and only with Details on,
/// the pane drawn and a timer picked; the next read is due the interval
/// after the last began (#3510).
#[test]
fn details_read_at_the_interval_while_the_stand_is_still() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    for every in ReadEvery::ALL {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.station_mut().stand = Some(sim_stand(1));
        app.stands.details_open = true;
        app.stands.read_every = every;
        let at = |app: &mut TimegrapherApp, t: f64| {
            // Twice: the answer is taken in the frame after.
            for _ in 0..2 {
                frame_at(app, &ctx, Some(t), Vec::new());
            }
            reads()
        };
        let first = at(&mut app, 10.0);
        let s = every.seconds().unwrap_or(60.0);
        assert_eq!(
            at(&mut app, 10.0 + 0.9 * s),
            first,
            "{every:?}: not due yet"
        );
        let timed = usize::from(every != ReadEvery::AfterTurns);
        assert_eq!(at(&mut app, 10.0 + s), first + timed, "{every:?}: due");
        assert_eq!(at(&mut app, 10.0 + 1.9 * s), first + timed, "{every:?}");
        assert_eq!(at(&mut app, 10.0 + 2.0 * s), first + 2 * timed, "{every:?}");
        app.stands.details_open = false;
        let off = at(&mut app, 10.0 + 9.0 * s);
        assert_eq!(off, first + 2 * timed, "{every:?}: none with Details off");
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A read that fails says so where the values would be, and the next
/// interval tries again (#3510).
#[test]
fn a_failed_read_says_so_and_is_tried_again() {
    fn unplugged(_: &StandId) -> Result<Details, String> {
        Err("it isn't there".into())
    }
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    app.stands.details_open = true;
    for over in [false, true] {
        app.stands.details_on_drawing = over;
        let start = if over { 100.0 } else { 0.0 };
        DETAILS.with(|d| *d.borrow_mut() = Some(unplugged));
        let mut texts = Vec::new();
        for _ in 0..2 {
            texts = frame_at(&mut app, &ctx, Some(start + 10.0), Vec::new()).0;
        }
        let says = |texts: &[(String, egui::Pos2)]| {
            (texts.iter()).any(|t| {
                t.0.starts_with("Couldn't read the stand (") && t.0.ends_with("it isn't there")
            })
        };
        assert!(says(&texts), "{texts:?}");
        assert!(!has(&texts, "7.4 V"), "{texts:?}");
        DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
        for _ in 0..2 {
            texts = frame_at(&mut app, &ctx, Some(start + 15.0), Vec::new()).0;
        }
        assert!(!says(&texts) && has(&texts, "7.4 V"), "{texts:?}");
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A still stand unplugged with Details on: once a read fails, the ports
/// are listed again, and the pane says "Not connected", not "Still" beside
/// a read that says it isn't there (#3661). One still listed stays.
#[test]
fn a_still_stand_whose_read_fails_is_looked_for() {
    use super::position_card::StandDoing;
    fn unplugged(_: &StandId) -> Result<Details, String> {
        Err("it isn't there".into())
    }
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    app.stands.details_open = true;
    let look = |app: &mut TimegrapherApp, read, at: f64, gone: bool| {
        DETAILS.with(|d| *d.borrow_mut() = Some(read));
        app.stands.lister = match gone {
            true => |_| Vec::new(),
            false => |_| crate::app::stand_row::tests::two_found().stands,
        };
        for _ in 0..2 {
            frame_at(app, &ctx, Some(at), Vec::new());
        }
        app.bench.test.stand_watch = Default::default();
        app.follow_stand_watch();
        frame_at(app, &ctx, Some(at), Vec::new()).0
    };
    let texts = look(&mut app, sim_read, 10.0, true);
    assert!(has(&texts, STILL), "read, so not looked for: {texts:?}");
    let texts = look(&mut app, unplugged, 20.0, false);
    assert!(has(&texts, STILL), "still listed: {texts:?}");
    // A test has its own rules for a stand gone.
    let on = crate::reserve::Test::new(app.shown_position(), true, String::new(), 0.0);
    app.bench.test.reserve = Some(on);
    let texts = look(&mut app, unplugged, 25.0, true);
    assert!(has(&texts, STILL), "in a test: {texts:?}");
    app.bench.test.reserve = None;
    let texts = look(&mut app, unplugged, 30.0, true);
    assert_eq!(app.stand_doing(), Some(StandDoing::NotConnected));
    assert!(has(&texts, NOT_CONNECTED), "{texts:?}");
    assert!(!has(&texts, STILL), "{texts:?}");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A stand the E-STOP holds at rest in a position the app knows has its
/// angles on Should be; one whose position is lost has none (#3661).
#[test]
fn should_be_is_kept_through_an_e_stop_at_rest() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    app.stands.details_open = true;
    if let Some((_, _, Some(pose))) = &mut app.stands.pane_pose {
        (pose.tilt_deg, pose.rotation_deg) = (50.0, 51.0);
    }
    app.e_stop();
    let shown = |app: &mut TimegrapherApp| {
        frame(app, &ctx, Vec::new());
        let (texts, _) = frame(app, &ctx, Vec::new());
        ["+50°", "+51°", "Not known"].map(|w| has(&texts, w))
    };
    assert_eq!(shown(&mut app), [true, true, false]);
    let id = app.station().stand.clone().unwrap();
    app.stand_motion(&id).set_lost(true);
    assert_eq!(shown(&mut app), [false, false, true]);
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// The blue plates of lit values in `out`.
fn lit_plates(ctx: &egui::Context, out: &egui::FullOutput) -> usize {
    let blue = theme::palette(ctx.style().visuals.dark_mode)
        .accent
        .gamma_multiply(0.45);
    let is_lit = |s: &egui::Shape| matches!(s, egui::Shape::Rect(r) if r.fill == blue);
    out.shapes.iter().filter(|c| is_lit(&c.shape)).count()
}

/// The simulated stand, taking its time as a real one does, held open on
/// the bench as a test's, its last turn's reads kept by the app's motion.
fn turning_stand(app: &mut TimegrapherApp) -> std::sync::Arc<stand_turn::Motion> {
    still_stand(app);
    let id = app.station().stand.clone().unwrap();
    let motion = app.stand_motion(&id);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stop.clone();
    app.bench.test.stand = Some(stand_turn::TestStand::with(
        stop,
        motion.clone(),
        move || {
            let t = timegrapher_core::stand::bench::sim_turner(flag);
            Ok(Box::new(t))
        },
    ));
    motion
}

/// Turn the bench's stand from −90° to rotation `to`, its tilt level.
fn turn_to(app: &mut TimegrapherApp, to: f64) {
    app.bench.test.stand.as_mut().unwrap().turn(Stop::Typed {
        name: "There".into(),
        tilt_deg: 0.0,
        rotation_deg: to,
    });
}

/// [`turning_stand`] stopped part way through a turn.
fn stalled_stand(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
) -> std::sync::Arc<stand_turn::Motion> {
    let motion = turning_stand(app);
    // So far, 9 s, that a busy machine can't be too late to stop it.
    turn_to(app, 170.0);
    let turned = |app: &TimegrapherApp| {
        let d = app.stands.pane_drawn.as_ref();
        d.map_or(-90.0, |d| d.1.rotation_deg)
    };
    for _ in 0..READ_FRAMES {
        frame(app, ctx, Vec::new());
        if turned(app) > -85.0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    app.bench.test.stand.as_mut().unwrap().let_go();
    // Its port closed too: until then the pane reads no Details.
    while app.bench.test.stand.as_ref().unwrap().closing() {
        std::thread::sleep(Duration::from_millis(5));
    }
    motion
}

/// `app`'s stand, drawn where it was, on its first turn of the run, to
/// the card's Dial Down.
fn first_turn(app: &mut TimegrapherApp, ctx: &egui::Context) {
    pane_texts(app, ctx, 1240.0, 1100.0);
    let id = app.station().stand.clone().unwrap();
    let motion = app.stand_motion(&id);
    motion.set_lost(true);
    motion.starts(Some(&super::position::Position::DialDown.core().into()));
}

/// The first turn of a run, under "Not known": where the stand is going,
/// in the user's Position Names (Hugh 211 on #3567), as wide as the pane
/// is and narrow, Details on the drawing or not. Under a position's name,
/// "Turning" alone, and before its thread has the turn too.
#[test]
fn a_first_turn_names_where_it_goes_under_not_known() {
    use timegrapher_core::position_names::PositionNames;
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let shows = |texts: &[String], what: &str| texts.iter().any(|t| t == what);
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    first_turn(&mut app, &ctx);
    let id = app.station().stand.clone().unwrap();
    let motion = app.stand_motion(&id);
    for (over, w) in [
        (false, 1240.0),
        (false, 380.0),
        (true, 1240.0),
        (true, 480.0),
    ] {
        app.stands.details_open = over;
        app.stands.details_on_drawing = over;
        let texts = pane_texts(&mut app, &ctx, w, 1100.0);
        assert!(shows(&texts, "Not known"), "{texts:?}");
        assert!(shows(&texts, "Turning to Dial Down…"), "{texts:?}");
        assert!(!shows(&texts, "Turning"), "{texts:?}");
    }
    app.position_names = PositionNames::HourDown;
    motion.starts(Some(&super::position::Position::CrownDown.core().into()));
    let texts = pane_texts(&mut app, &ctx, 1240.0, 1100.0);
    assert!(shows(&texts, "Turning to 3 Down…"), "{texts:?}");
    let alone = |app: &mut TimegrapherApp, name: &str| {
        let texts = pane_texts(app, &ctx, 1240.0, 1100.0);
        assert!(shows(&texts, name) && shows(&texts, "Turning"), "{texts:?}");
    };
    motion.set_lost(false);
    alone(&mut app, "Dial Down");
    motion.set_lost(true);
    motion.starts(None);
    alone(&mut app, "Not known");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// During a turn, before it ends, Details' values and the drawing follow
/// the servos, whatever Read Every says, Details on the drawing or not;
/// what changes sits on blue, which nothing did as it was first read. The
/// drawing follows with Details off too (#3510). The first turn of a run:
/// the name is "Not known" until it arrives (Hugh 211 on #3449).
#[test]
fn details_and_the_drawing_follow_the_stand_as_it_turns() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let kinds = ReadEvery::ALL.map(|e| (Some(e), e == ReadEvery::OneSecond));
    for (every, over) in kinds.into_iter().chain([(None, false)]) {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let motion = turning_stand(&mut app);
        app.stands.details_open = every.is_some();
        app.stands.details_on_drawing = over;
        app.stands.read_every = every.unwrap_or_default();
        let wait = || std::thread::sleep(Duration::from_millis(5));
        for _ in 0..READ_FRAMES {
            if app.stands.details.got.is_some() || every.is_none() {
                break;
            }
            let (_, out) = frame(&mut app, &ctx, Vec::new());
            assert_eq!(lit_plates(&ctx, &out), 0, "{every:?}: lit as first read");
            wait();
        }
        motion.set_lost(true);
        // Far enough, 2 s, for a busy machine to draw it on its way.
        turn_to(&mut app, -30.0);
        let (mut angles, mut drawn, mut lit) = (Vec::new(), Vec::new(), 0);
        for _ in 0..READ_FRAMES {
            let (texts, out) = frame(&mut app, &ctx, Vec::new());
            if !motion.moving() {
                break;
            }
            lit = lit.max(lit_plates(&ctx, &out));
            let named = has(&texts, "Dial Down");
            assert!(has(&texts, "Not known") && !named, "{texts:?}");
            assert!(has(&texts, "Turning to There…"), "{texts:?}");
            let got = app.stands.details.got.as_ref();
            let pose = got.and_then(|(d, _)| d.as_ref().unwrap().pose());
            if let Some(p) = pose {
                let words = angle_words(p.rotation_deg);
                assert!(has(&texts, &words), "{words}: {texts:?}");
                angles.push(p.rotation_deg);
            }
            drawn.extend(app.stands.pane_drawn.as_ref().map(|d| d.1.rotation_deg));
            wait();
        }
        assert!(!motion.moving(), "{every:?}: the turn ended");
        let (texts, _) = frame(&mut app, &ctx, Vec::new());
        assert!(has(&texts, "Dial Down"), "arrived: {texts:?}");
        let on_the_way = |v: &mut Vec<f64>| {
            v.retain(|d| (-89.9..-30.1).contains(d));
            v.dedup();
            v.len()
        };
        assert!(on_the_way(&mut drawn) > 3, "{every:?}: {drawn:?}");
        if every.is_some() {
            assert!(on_the_way(&mut angles) > 3, "{every:?}: {angles:?}");
            assert!(lit > 0, "{every:?}: nothing lit");
        }
        app.bench.test.stand = None;
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Once a turn finishes, its line has gone to the app's log, and Details,
/// read again after it, still say its heaviest load, which the servos
/// don't keep (#3537).
#[test]
fn details_keep_the_heaviest_load_after_a_turn() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let motion = turning_stand(&mut app);
    app.stands.details_open = true;
    turn_to(&mut app, -80.0);
    let mut seen = Vec::new();
    for _ in 0..READ_FRAMES {
        seen = frame(&mut app, &ctx, Vec::new()).0;
        let read = app.stands.details.reading.is_none();
        if !motion.moving() && read && app.stands.details.turns_read == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!motion.moving(), "the turn ended");
    assert_eq!(motion.live.take_turned(), None, "logged");
    assert!(has(&seen, "Heaviest load"), "{seen:?}");
    assert!(has(&seen, "8.6% in 1 turn"), "{seen:?}");
    app.bench.test.stand = None;
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A turn that stops part way: the drawing stays at the last angles read,
/// under "Not known" and what a pick does, no position named; so too held
/// by the E-STOP, its own line under the name (#3510, Hugh 211 on #3449).
#[test]
fn the_drawing_stays_where_a_turn_stalled() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let motion = stalled_stand(&mut app, &ctx);
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    let last = motion.live.last().unwrap().1.pose().unwrap();
    assert!((-85.0..169.0).contains(&last.rotation_deg), "{last:?}");
    assert_eq!(app.stands.pane_drawn.as_ref().map(|d| d.1), Some(last));
    let pick = "Pick a position on the Current Position card to turn the stand there.";
    assert!(has(&texts, "Not known") && has(&texts, pick), "{texts:?}");
    assert!(!has(&texts, "Dial Down"), "{texts:?}");
    // Held by the E-STOP part way: the pick waits for All Clear.
    app.e_stop();
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    assert!(app.stands.pane_drawn.is_some());
    assert!(
        has(&texts, "Not known") && has(&texts, "Held by E-STOP"),
        "{texts:?}"
    );
    assert!(!has(&texts, pick), "{texts:?}");
    app.all_clear();
    // Read by Details since, where that says; with Details off, where the
    // turn's checks last did.
    let read = timegrapher_core::stand::bench::sim_details();
    let since = read.pose().unwrap();
    assert_ne!(since, last);
    let d = &mut app.stands.details;
    d.of = app.stations[0].stand.clone();
    d.got = Some((Ok(read), "12:00:00".into()));
    d.live_read = motion.live.last().unwrap().0;
    for (open, at) in [(true, since), (false, last)] {
        app.stands.details_open = open;
        let doing = app.stand_doing();
        assert_eq!(app.stand_drawn_at(doing, None), Some(at), "{open}");
    }
    // Set Up moves it: those angles say nothing any more.
    stand_turn::tests::open_fakes(&Default::default());
    app.open_set_up(&ctx, 0, false);
    stand_turn::tests::OPENER.with(|o| *o.borrow_mut() = None);
    assert!(app.stands.setup.is_some());
    frame(&mut app, &ctx, Vec::new());
    assert!(app.stands.pane_drawn.is_none());
}

/// A value lights as its words change and goes out 1 s after they last
/// did; the first read lights nothing, nor does the other servo's (#3510).
#[test]
fn a_value_lights_until_a_second_after_it_last_changed() {
    let mut lit = Lit::default();
    let mut at = |t: f64, words: &str| lit.left("Tilt", "Reads", words, t).is_some();
    assert!(!at(0.0, "0°"), "first read");
    assert!(!at(0.5, "0°"));
    assert!(at(1.0, "1°") && at(1.5, "1°"));
    assert!(at(1.9, "2°"));
    assert!(
        at(2.8, "2°"),
        "a second from the last change, not the first"
    );
    assert!(!at(2.95, "2°"));
    assert!(lit.left("Rotation", "Reads", "5°", 1.0).is_none());
}

/// A switch to another stand lights nothing, though its values differ
/// (#3510).
#[test]
fn another_stand_lights_nothing() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    app.stands.details_open = true;
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new());
    }
    // Every value kept is another than the next stand's.
    let was = &mut app.stands.details.lit.0;
    assert!(!was.is_empty());
    was.values_mut().for_each(|v| v.0.push('!'));
    app.station_mut().stand = Some(sim_stand(2));
    for _ in 0..3 {
        let (_, out) = frame(&mut app, &ctx, Vec::new());
        assert_eq!(lit_plates(&ctx, &out), 0);
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// On the drawing: the angle, speed, load, current, voltage and
/// temperature in that order, then faults only when there are any
/// (#3510).
#[test]
fn faults_are_on_the_drawing_only_when_there_are_any() {
    let read = timegrapher_core::stand::bench::sim_details();
    let mut c = Column::all(&read, None).remove(0);
    let names = |c: &Column| -> Vec<_> { c.on_the_drawing().iter().map(|v| v.0).collect() };
    let mut want = vec![
        "Reads",
        "Speed",
        "Load",
        "Current",
        "Voltage",
        "Temperature",
    ];
    assert_eq!(names(&c), want);
    let faults = c.changing.iter_mut().find(|v| v.0 == FAULTS).unwrap();
    faults.1 = "too hot".into();
    want.push("Faults");
    assert_eq!(names(&c), want);
}

/// On the drawing, at the pane's sizes from a 2560 wide window's to less
/// than an 800 wide one's: the position name, the state, each servo's
/// column and the pane's edges never overlap, and the name goes beside
/// the left column where the drawing is too short for both (#3510).
#[test]
fn the_name_and_the_columns_on_the_drawing_never_overlap() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let mut beside = 0;
    let pick = "Pick a position on the Current Position card to turn the stand there.";
    let ctx = themed();
    let still = &mut TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(still);
    let stalled = &mut TimegrapherApp::with_devices(Vec::new(), None);
    stalled_stand(stalled, &ctx);
    let turning = &mut TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(turning);
    first_turn(turning, &ctx);
    let sizes = [
        (1240.0, 1100.0),
        (1240.0, 520.0),
        (640.0, 300.0),
        (480.0, 420.0),
        (480.0, 230.0),
        (380.0, 560.0),
        (380.0, 180.0),
        (260.0, 160.0),
    ];
    let states = [
        (still, "Dial Down", "Still"),
        (stalled, "Not known", pick),
        (turning, "Not known", "Turning to Dial Down…"),
    ];
    for (app, name, state) in states {
        for (w, h) in sizes {
            app.stands.details_open = true;
            app.stands.details_on_drawing = true;
            pane_galleys(app, &ctx, w, h);
            let texts = pane_galleys(app, &ctx, w, h);
            let at = |what: &str| {
                let of = texts.iter().filter(|t| t.0 == what);
                let v: Vec<egui::Rect> = of.map(|t| t.1).collect();
                assert!(!v.is_empty(), "{what} at {w} by {h}: {texts:?}");
                v
            };
            let mut blocks = vec![at(name)[0].union(at(state)[0])];
            for (head, x) in [("Rotation", 0), ("Tilt", 1)] {
                let foot = at("25 °C");
                blocks.push(at(head)[0].union(foot[x]).expand(PLATE_MARGIN - 0.5));
            }
            for (i, a) in blocks.iter().enumerate() {
                assert!(a.left() >= 0.0 && a.right() <= w, "{a:?} in {w}");
                for b in &blocks[i + 1..] {
                    assert!(!a.intersects(*b), "{a:?} {b:?} at {w} by {h}");
                }
            }
            beside += usize::from(blocks[0].left() > blocks[1].right());
        }
    }
    assert!((1..24).contains(&beside), "{beside} beside the column");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// The E-STOP part way through a turn after earlier ones arrived: no
/// position is named, until All Clear lets the turn finish; held at rest,
/// the position it holds is (Walter 297 on #3567).
#[test]
fn held_part_way_no_position_is_named_though_earlier_turns_arrived() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let motion = turning_stand(&mut app);
    let names = |app: &mut TimegrapherApp, name: &str, state: &str| {
        let (texts, _) = frame(app, &ctx, Vec::new());
        assert!(has(&texts, name) && has(&texts, state), "{texts:?}");
        assert_eq!(has(&texts, "Dial Down"), name == "Dial Down", "{texts:?}");
    };
    app.e_stop();
    names(&mut app, "Dial Down", "Held by E-STOP");
    app.all_clear();
    turn_to(&mut app, 60.0);
    assert!(!motion.lost(), "it had arrived");
    app.e_stop();
    names(&mut app, "Not known", "Held by E-STOP");
    // Held, it isn't turning: Details are read again, by its thread, at
    // the interval too.
    app.stands.details_open = true;
    for t in [100.0, 200.0] {
        app.stands.details.reading = None;
        frame_at(&mut app, &ctx, Some(t), Vec::new());
        assert_eq!(app.stands.details.read_at, Some(t));
        let alone = matches!(app.stands.details.reading, Some(Reading::Own(_)));
        assert!(!alone, "asked of its thread at {t}");
    }
    app.stands.details_open = false;
    app.all_clear();
    names(&mut app, "Dial Down", "Turning");
    app.bench.test.stand = None;
}

/// Where Details go over a drawing: the name above the left column where
/// both fit; beside it where they don't and the gap between the columns
/// takes it; else the drawing grows (#3510).
#[test]
fn the_name_goes_above_the_column_or_beside_it() {
    let (name, plate) = (Vec2::new(120.0, 50.0), Vec2::new(80.0, 150.0));
    let v = Vec2::new;
    let tall = over(v(500.0, 400.0), name, [plate; 2]);
    assert_eq!((tall.height, tall.name), (400.0, v(10.0, 10.0)));
    assert_eq!(tall.plates, [v(10.0, 240.0), v(410.0, 240.0)]);
    let short = over(v(500.0, 200.0), name, [plate; 2]);
    assert_eq!((short.height, short.name), (200.0, v(100.0, 10.0)));
    let narrow = over(v(250.0, 200.0), name, [plate; 2]);
    assert_eq!((narrow.height, narrow.name), (230.0, v(10.0, 10.0)));
    assert_eq!(narrow.plates[0].y, 70.0, "under the name");
}

/// The toolbar (#3510): On Drawing does nothing while Details is off and
/// puts the values on the drawing while it is on; Set Up… is in the
/// toolbar, no button among the words.
#[test]
fn on_drawing_moves_details_onto_the_drawing() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    frame(&mut app, &ctx, Vec::new());
    let events = click(&ctx, ON_DRAWING);
    frame(&mut app, &ctx, events);
    assert!(!app.stands.details_on_drawing, "greyed with Details off");
    app.stands.details_open = true;
    frame(&mut app, &ctx, Vec::new());
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    assert!(has(&texts, SHOULD_BE) && has(&texts, SET_UP), "{texts:?}");
    let events = click(&ctx, ON_DRAWING);
    frame(&mut app, &ctx, events);
    assert!(app.stands.details_on_drawing);
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    assert!(!has(&texts, SHOULD_BE), "{texts:?}");
    assert!(has(&texts, "7.4 V") && has(&texts, STILL), "{texts:?}");
    let words = pane_texts(&mut app, &ctx, 1000.0, 700.0);
    assert!(!words.iter().any(|t| t == SET_UP), "{words:?}");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Hovering over a value on the drawing names it, on either servo's
/// column (#3510).
#[test]
fn hovering_a_value_on_the_drawing_names_it() {
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    app.stands.details_open = true;
    app.stands.details_on_drawing = true;
    frame(&mut app, &ctx, Vec::new());
    let (texts, _) = frame(&mut app, &ctx, Vec::new());
    assert!(!has(&texts, "Voltage"), "{texts:?}");
    let volts: Vec<_> = texts.iter().filter(|t| t.0 == "7.4 V").collect();
    assert_eq!(volts.len(), 2, "one on each servo's column: {texts:?}");
    for (_, at) in volts {
        // The hover is found, then laid out, before it shows.
        for _ in 0..3 {
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(*at)]);
        }
        let (texts, _) = frame(&mut app, &ctx, Vec::new());
        assert!(has(&texts, "Voltage"), "{texts:?}");
        assert!(!has(&texts, "Current"), "only its own name: {texts:?}");
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// Details' values and the drawing from before a turn made while nothing
/// drew the pane (a locked screen) are not shown under where the stand is
/// now: neither shows until the next read and picture.
#[test]
fn nothing_from_before_a_hidden_turn_is_shown_after_it() {
    use crate::app::position::Position;
    let pictures = |out: &egui::FullOutput| {
        let textured = |s: &egui::Shape| matches!(s, egui::Shape::Mesh(m) if m.texture_id != Default::default());
        out.shapes.iter().filter(|c| textured(&c.shape)).count()
    };
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    app.stands.details_open = true;
    let drawn = |app: &mut TimegrapherApp| {
        for _ in 0..READ_FRAMES {
            let (texts, out) = frame(app, &ctx, Vec::new());
            if has(&texts, "Voltage") && pictures(&out) == 1 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    };
    assert!(drawn(&mut app), "read and drawn at Dial Down");
    let id = app.station().stand.clone().unwrap();
    let motion = app.stand_motion(&id);
    motion.starts(Some(&Position::CrownRight.core().into()));
    motion.ended(true);
    app.set_position(Position::CrownRight);
    let pose = StandPose {
        tilt_deg: 0.0,
        rotation_deg: 0.0,
    };
    app.stands.pane_pose = Some((id, Position::CrownRight, Some(pose)));
    // The next read fails, so no value shown is a new one.
    DETAILS.with(|d| *d.borrow_mut() = Some(|_| Err("no answer".into())));
    let (texts, out) = frame(&mut app, &ctx, Vec::new());
    assert!(
        has(&texts, "Crown Right") && has(&texts, STILL),
        "{texts:?}"
    );
    assert!(!has(&texts, "Voltage"), "{texts:?}");
    // A busy machine can have Crown Right's drawn by now (#4208).
    let made = app.stands.pane_drawing.as_ref().and_then(|d| d.made_at());
    let made = made.map(|p| (p.tilt_deg, p.rotation_deg));
    assert!(
        pictures(&out) == 0 || made == Some((0.0, 0.0)),
        "Crown Right drawn at {made:?}"
    );
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    assert!(drawn(&mut app), "read and drawn at Crown Right");
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// A stand read away from where a test turned it: the pane says its
/// position isn't known and draws it where it reads, never the test's
/// position beside values that deny it. A read of a stand resting where it
/// should, or one the app isn't told of the turn of yet, changes nothing.
#[test]
fn a_stand_knocked_in_a_test_is_not_known() {
    use crate::app::position::Position;
    DETAILS.with(|d| *d.borrow_mut() = Some(sim_read));
    let read = timegrapher_core::stand::bench::sim_details()
        .pose()
        .unwrap();
    let off = StandPose {
        rotation_deg: read.rotation_deg + 30.0,
        ..read
    };
    let near = StandPose {
        rotation_deg: read.rotation_deg + 1.5,
        ..read
    };
    let (here, other) = (Position::DialDown, Position::CrownUp);
    for (goal, turned_to, in_test, known) in [
        (off, here, true, false),
        (near, here, true, true),
        (off, other, true, true),
        // The card's to notice (#3658).
        (off, here, false, true),
    ] {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let motion = turning_stand(&mut app);
        let id = app.station().stand.clone().unwrap();
        motion.starts(Some(&turned_to.core().into()));
        motion.ended(true);
        app.stands.pane_pose = Some((id, here, Some(goal)));
        if in_test {
            app.bench.test.guided = Some(guided::Test::new());
        }
        assert_eq!(app.position_editable(), !in_test);
        app.stands.details_open = true;
        let mut texts = Vec::new();
        for _ in 0..READ_FRAMES {
            texts = frame(&mut app, &ctx, Vec::new()).0;
            if has(&texts, "Voltage") {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(has(&texts, "Voltage"), "{texts:?}");
        let what = format!("{goal:?} {turned_to:?} {in_test}: {texts:?}");
        assert_eq!(motion.lost(), !known, "{what}");
        assert_eq!(has(&texts, "Dial Down"), known, "{what}");
        assert_eq!(has(&texts, "Not known"), !known, "{what}");
        // The card says the same.
        assert_eq!(app.names_no_position(), !known, "{what}");
        app.bench.test.stand = None;
    }
    DETAILS.with(|d| *d.borrow_mut() = None);
}

/// What a turn read last, as the stand arrived, stays on show once the
/// turn ends for the app, a frame drawn while the sound catches up or not.
#[test]
fn what_a_turn_read_last_stays_once_the_sound_catches_up() {
    for between in [false, true] {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let motion = turning_stand(&mut app);
        app.stands.details_open = true;
        app.bench.test.stand.as_mut().unwrap().confirm(true);
        let hears = |app: &TimegrapherApp, to| app.bench.test.stand.as_ref().unwrap().hears(to);
        hears(&app, Some(std::time::Instant::now()));
        turn_to(&mut app, -80.0);
        wait("never read", || motion.live.last().is_some());
        frame(&mut app, &ctx, Vec::new());
        wait("never arrived", || motion.unheard());
        if between {
            frame(&mut app, &ctx, Vec::new());
        }
        hears(&app, None);
        let (texts, _) = frame(&mut app, &ctx, Vec::new());
        assert!(has(&texts, "Voltage"), "{between}: {texts:?}");
        app.bench.test.stand = None;
    }
}

/// While the app asks whether the stand matches its drawing, the pane
/// behind draws it where the question does, not where the pick will turn
/// it (#4799).
#[test]
fn the_pane_draws_the_stand_where_the_question_has_it() {
    use crate::app::position::Position;
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    still_stand(&mut app);
    stand_turn::tests::open_fakes_unconfirmed(&Default::default());
    app.stands.lister = |ids| {
        ids.iter()
            .map(crate::app::card_turn::tests::found)
            .collect()
    };
    // Where the pick will turn it, by its Set Up.
    let pick = Position::CrownDown;
    let (id, _, there) = app.stands.pane_pose.take().unwrap();
    app.stands.pane_pose = Some((id, pick, there));
    app.pick_position(pick);
    for _ in 0..READ_FRAMES {
        app.follow_card_turn();
        if app.asking_stand().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let asked = app.asking_stand().expect("never asked").asked_pose();
    let texts = pane_texts(&mut app, &ctx, 1240.0, 1100.0);
    assert_ne!(asked, there);
    assert_eq!(app.stands.pane_drawn.as_ref().map(|d| d.1), asked);
    let there = asked.map(|p| format!("rotation {}", angle_words(p.rotation_deg)));
    let said = |t: &String| t.contains(there.as_ref().unwrap());
    assert!(texts.iter().any(said), "{there:?}: {texts:?}");
    stand_turn::tests::OPENER.with(|o| *o.borrow_mut() = None);
}
