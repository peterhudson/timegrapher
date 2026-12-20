use super::*;
use crate::app::menus::MenuCommand;
use crate::app::stand_row::tests::sim_stand;
use crate::app::tests::themed;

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
/// and where the card says the watch is, says it isn't known and offers
/// Set Up…, with no drawing, so no line about one (Hugh 211 on #3358).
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
            "Set Up…".to_string(),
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
        layout(Vec2::new(2000.0, 600.0), words),
        Layout::Beside(600.0)
    );
    // Square: under gives 600 where beside gives 476.
    assert_eq!(layout(Vec2::new(800.0, 800.0), words), Layout::Under(600.0));
    // Tall: under, as wide as the pane.
    assert_eq!(
        layout(Vec2::new(500.0, 1200.0), words),
        Layout::Under(500.0)
    );
    // A tie goes beside.
    assert_eq!(
        layout(Vec2::new(1124.0, 1000.0), 200.0),
        Layout::Beside(800.0)
    );
    assert_eq!(
        layout(Vec2::new(800.0, 1000.0), 200.0),
        Layout::Under(800.0)
    );
    // No cap: well past the old 360 pt in a 1200 pt pane.
    assert_eq!(
        layout(Vec2::new(1200.0, 1200.0), words),
        Layout::Under(1000.0)
    );
    assert_eq!(
        layout(Vec2::new(1800.0, 1200.0), words),
        Layout::Beside(1200.0)
    );
    // Too small for either, the pane scrolling: a short, wide pane keeps
    // its words in view beside a 120 pt drawing (Walter 281 on #3358);
    // a narrow one puts them under it.
    assert_eq!(
        layout(Vec2::new(2000.0, 100.0), words),
        Layout::Beside(120.0)
    );
    assert_eq!(layout(Vec2::new(300.0, 200.0), words), Layout::Under(120.0));
}

/// Set Up… in the pane opens Set Up over Settings at Stations, where Set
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
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.stand_pane(ui));
        });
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
    assert!(texts.iter().any(|t| t == "Set Up…"), "{texts:?}");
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

/// The Stand icon sits after Scope in the bar's first group (#3336).
/// With no servo stand on the station on show it is greyed, its hover
/// "Only for a station with a servo stand", and a click opens nothing;
/// with one it shows and hides the pane like the other icons. View >
/// Stand does the same, greyed alike. A pane left showing when its
/// stand is unpaired can still be hidden from its icon.
#[test]
fn the_stand_icon_toggles_the_pane_and_greys_with_no_servo_stand() {
    let core = crate::app::pane_groups()[0].2;
    assert_eq!(core, [Pane::Strip, Pane::Sound, Pane::Scope, Pane::Stand]);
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
