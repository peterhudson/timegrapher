use super::*;
use crate::app::menus::MenuCommand;
use crate::app::stand_row::tests::sim_stand;
use crate::app::tests::themed;

/// The texts drawn by one frame of the Stand pane, `w` by `h`.
fn pane_texts(app: &mut TimegrapherApp, ctx: &egui::Context, w: f32, h: f32) -> Vec<String> {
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
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
    }
    texts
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
/// and where the card says the watch is, says it isn't known, offers Set
/// Up…, and has the last line where there is room, which goes first
/// where there isn't.
#[test]
fn the_stand_pane_names_its_stand_and_position() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    app.set_position(super::position::Position::CrownUp);
    let texts = pane_texts(&mut app, &ctx, 1000.0, 400.0);
    let station = app.station_title(app.bench.station);
    for want in [
        format!("{station}'s stand"),
        "Crown Up".to_string(),
        NOT_KNOWN.to_string(),
        "Set Up…".to_string(),
        LOOKS_DIFFERENT.to_string(),
    ] {
        assert!(texts.contains(&want), "{want}: {texts:?}");
    }
    let narrow = pane_texts(&mut app, &ctx, 200.0, 400.0);
    assert!(!narrow.iter().any(|t| t == LOOKS_DIFFERENT), "{narrow:?}");
    assert!(narrow.iter().any(|t| t == "Crown Up"), "{narrow:?}");
}
