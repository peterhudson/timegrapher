//! A run-down's panes, from the layout the app starts with.

use super::*;
use crate::app::tests::painted_text;
use crate::app::theme;
use eframe::egui;

/// `n` whole hours from the wind.
fn hours(n: u32) -> Vec<run_down::Placed> {
    (0..n)
        .map(|h| run_down::Placed {
            step: 1,
            of: None,
            from_h: f64::from(h),
            to_h: f64::from(h + 1),
            hour: serde_json::from_value(serde_json::json!({
                "hour": h, "span_s": 3600.0, "rate_s_per_day": 4.0,
                "amplitude_deg": 280.0, "beat_error_ms": 0.2, "read_s": 3600.0,
            }))
            .unwrap(),
        })
        .collect()
}

/// The height of the row of tabs holding `pane`.
fn row_h(app: &TimegrapherApp, pane: Pane) -> f32 {
    let tiles = &app.bench.panes_view.panes.tiles;
    let tabs = tiles.parent_of(tiles.find_pane(&pane).unwrap()).unwrap();
    tiles.rect(tabs).unwrap().height()
}

/// A run opened from the layout the app starts with, both panes hidden:
/// its row is never shrunk while the takes are read, and is grown for the
/// run once they are, so the Isochronism pane in it has room for its plot.
/// Both panes say it reads, and then which steps it doesn't (Hugh 213 on
/// #3496).
#[test]
fn a_run_opened_from_the_starting_layout_shows_its_plot() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let size = egui::Vec2::new(1280.0, 1000.0);
    let draw = |app: &mut TimegrapherApp| -> String {
        let mut text = String::new();
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            text = painted_text(&ctx.run(input, |ctx| app.panels(ctx)));
        }
        text
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    draw(&mut app);
    let before = row_h(&app, Pane::Scope);
    let (tx, rx) = channel();
    let line = run_down::reading("Down");
    app.bench.test.run_down = Some(RunDownView::Reading(Reading {
        rx,
        id: String::new(),
        plan: "Down".into(),
        line: line.clone(),
        takes: Vec::new(),
        reveal: true,
    }));
    app.run_down_follow();
    let text = draw(&mut app);
    assert!(text.contains(&line), "{text}");
    let strip = "This tab shows a test plan's run";
    assert!(text.contains(strip), "{text}");
    let reading = row_h(&app, Pane::PowerReserve);
    assert!(reading + 1.0 >= before, "shrunk: {before} to {reading}");
    app.reveal_pane(Pane::Isochronism);
    let text = draw(&mut app);
    assert!(
        text.contains(&line) && !text.contains("none heard"),
        "{text}"
    );
    app.reveal_pane(Pane::PowerReserve);
    let gone = "Step 4 is left out: its take is no longer here.";
    let rate = "Step 6 is left out of the isochronism: its beat rate differs.";
    tx.send(Ok(RunDown {
        caption: "Run-down of Down: 2 takes".into(),
        hours_caption: "Run-down of Down: 2 takes · Mean of 6 positions".into(),
        unread: vec![gone.into()],
        other_rate: Some(rate.into()),
        hours: hours(24),
        by_position: Vec::new(),
    }))
    .unwrap();
    app.run_down_follow();
    let text = draw(&mut app);
    assert!(text.contains(gone) && text.contains(rate), "{text}");
    // Each position has its own curve: only the hours are a mean.
    assert!(!text.contains("Mean of 6 positions"), "{text}");
    let shown = row_h(&app, Pane::Isochronism);
    assert!(shown > before + 50.0, "not grown: {before} to {shown}");
    // It comes into view that once: hidden, it stays so.
    crate::app::set_pane_visible(
        &mut app.bench.panes_view.panes.tiles,
        Pane::Isochronism,
        false,
    );
    app.run_down_follow();
    assert!(!crate::app::pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::Isochronism
    ));
    app.reveal_pane(Pane::PowerReserve);
    let text = draw(&mut app);
    assert!(text.contains(gone) && !text.contains(rate), "{text}");
    assert!(text.contains("Mean of 6 positions"), "{text}");
}

/// Another tab shown while a run is read (Felix 89, #3695): the window
/// draws on until it is read, and its takes are let go then, its own tab
/// still not shown. Shown again, it has the plot in view.
#[test]
fn a_run_read_behind_another_tab_lets_its_takes_go() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let take = PathBuf::from("/nowhere/W/takes/a cycle");
    let (tx, rx) = channel();
    app.bench.test.run_down = Some(RunDownView::Reading(Reading {
        rx,
        id: String::new(),
        plan: "Down".into(),
        line: run_down::reading("Down"),
        takes: vec![take.clone()],
        reveal: true,
    }));
    let at = app.shown_at;
    let other = app.add_station_on(None);
    app.show_station(other);
    app.tend_hidden_benches();
    assert_eq!(
        app.take_busy(&take, false).as_deref(),
        Some(RUN_DOWN_READING)
    );
    assert!(app.repaint_every().is_some(), "drawn once it is read");
    tx.send(Ok(RunDown {
        caption: "Run-down of Down: 2 takes".into(),
        hours_caption: "Run-down of Down: 2 takes".into(),
        unread: Vec::new(),
        other_rate: None,
        hours: hours(24),
        by_position: Vec::new(),
    }))
    .unwrap();
    app.tend_hidden_benches();
    assert_eq!(app.take_busy(&take, false), None);
    assert_eq!(app.repaint_every(), None);
    assert!(app.run_down_read().is_none(), "nothing on the tab shown");
    app.show_bench(at);
    assert!(app.run_down_read().is_some());
    assert!(crate::app::pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::Isochronism
    ));
}
