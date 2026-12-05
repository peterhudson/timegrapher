//! Settings shows its words whole and fits the window (#2965): warnings
//! wrap, no page scrolls on a screen 1080 pt high or more, Quartz
//! Correction is a page of its own, and the other sentences cut with "…"
//! wrap in room kept for them.

use super::tests::{painted_text, themed};
use super::*;
use timegrapher_core::clockstore::{ClockStore, DeviceClock};

/// A screen `w` by `h` points.
fn sized(w: f32, h: f32) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
        ..Default::default()
    }
}

/// The Settings window at `tab` on a screen `w` by `h`, after the frames
/// it takes to measure itself.
fn settings_at(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    tab: Tab,
    (w, h): (f32, f32),
) -> egui::FullOutput {
    app.settings_tab = Some(tab);
    let mut out = None;
    for _ in 0..3 {
        out = Some(ctx.run(sized(w, h), |ctx| app.settings_window(ctx)));
    }
    out.unwrap()
}

/// Every text painted, with its galley.
fn galleys(out: &egui::FullOutput) -> Vec<(egui::Pos2, std::sync::Arc<egui::Galley>)> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((t.pos, t.galley.clone())),
            _ => None,
        })
        .collect()
}

/// The painted galley whose text is `text`, which must be there.
fn galley_of(out: &egui::FullOutput, text: &str) -> (egui::Pos2, std::sync::Arc<egui::Galley>) {
    galleys(out)
        .into_iter()
        .find(|(_, g)| g.text() == text)
        .unwrap_or_else(|| panic!("{text:?} not painted: {}", painted_text(out)))
}

/// Painted whole: not cut with "…" on any row.
fn whole(g: &egui::Galley) -> bool {
    !g.elided && !g.rows.iter().any(|r| r.glyphs.iter().any(|c| c.chr == '…'))
}

/// An app whose input has an automatic gain switch the app can reach,
/// left on: Settings > Microphone shows the Automatic Gain row and its
/// warning.
fn with_agc() -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.meter.agc_read = Some(false);
    app
}

/// Six inputs kept.
fn six_kept(app: &mut TimegrapherApp) {
    let devices = (1..=6)
        .map(|i| DeviceClock {
            device: format!("USB Microphone {i}"),
            id: None,
            ppm: 12.5 - i as f64,
            ppm_sd: Some(0.3),
            span_s: 1500.0,
            measured_utc: "2026-11-20T10:00:00Z".into(),
            source: "measure".into(),
        })
        .collect();
    app.kept_clocks = Ok(ClockStore {
        devices,
        ..ClockStore::default()
    });
}

/// Spec test 1: the Automatic Gain warning is painted whole, wrapping, on
/// a large screen and on small ones; never cut with "…", the rest only on
/// hover.
#[test]
fn the_automatic_gain_warning_is_shown_whole() {
    let ctx = themed();
    for screen in [(2560.0, 1440.0), (1000.0, 800.0), (800.0, 600.0)] {
        let mut app = with_agc();
        let out = settings_at(&mut app, &ctx, Tab::Microphone, screen);
        let (_, g) = galley_of(&out, AGC_WARNING);
        assert!(whole(&g), "cut at {screen:?}");
        assert!(g.rows.len() > 1, "on one line at {screen:?}: {g:?}");
    }
}

/// Spec test 2: on a screen 1080 pt high or more, no Settings page
/// scrolls, Microphone with its Automatic Gain warning and Quartz
/// Correction with six inputs kept included.
/// Calibres is its table, which scrolls inside itself as a list.
#[test]
fn no_settings_page_scrolls_on_a_1080_screen() {
    let ctx = themed();
    for screen in [(2560.0, 1440.0), (1920.0, 1080.0)] {
        for tab in [
            Tab::General,
            Tab::Microphone,
            Tab::QuartzCorrection,
            Tab::WatchesFolder,
        ] {
            let mut app = with_agc();
            six_kept(&mut app);
            let _ = settings_at(&mut app, &ctx, tab, screen);
            let fit = ctx
                .data(|d| {
                    d.get_temp::<settings_pane::SettingsFit>(egui::Id::new(
                        settings_pane::SETTINGS_FIT,
                    ))
                })
                .unwrap();
            assert!(
                fit.content_h <= fit.room_h,
                "{tab:?} scrolls at {screen:?}: {fit:?}"
            );
            assert!(fit.content_h > 100.0, "{tab:?} drew nothing: {fit:?}");
        }
    }
    // Quartz Correction's six rows are drawn, on its own page.
    let mut app = with_agc();
    six_kept(&mut app);
    let out = settings_at(&mut app, &ctx, Tab::QuartzCorrection, (1920.0, 1080.0));
    let text = painted_text(&out);
    for i in 1..=6 {
        assert!(text.contains(&format!("USB Microphone {i}")), "{text}");
    }
}

/// Spec test 3: the sidebar lists five pages in order, Quartz Correction
/// after Microphone; each is kept under its own key, and a key kept
/// before it was a page still opens its page.
#[test]
fn quartz_correction_is_a_page_after_microphone() {
    let names: Vec<&str> = settings_window::TABS.iter().map(|t| t.2).collect();
    assert_eq!(
        names,
        [
            "General",
            "Microphone",
            "Quartz Correction",
            "Watches Folder",
            "Calibres"
        ]
    );
    assert_eq!(Tab::from_key("quartz_correction"), Tab::QuartzCorrection);
    assert_eq!(Tab::from_key("microphone"), Tab::Microphone);
    for t in settings_window::TABS {
        assert_eq!(Tab::from_key(t.0.key()), t.0);
    }
    // Microphone holds the input, its level and Hearing; Quartz
    // Correction is on its own page, under its title alone, and its name
    // in the sidebar is whole.
    let ctx = themed();
    let mut app = with_agc();
    six_kept(&mut app);
    let out = settings_at(&mut app, &ctx, Tab::Microphone, (1920.0, 1080.0));
    let text = painted_text(&out);
    for group in ["Level", "Hearing"] {
        assert!(text.lines().any(|l| l == group), "{group}: {text}");
    }
    assert!(!text.contains("USB Microphone 1"), "{text}");
    // Whole: not cut by the sidebar's edge either.
    let side = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Quartz Correction" => Some((
                t.pos.x + t.galley.size().x,
                c.clip_rect.right(),
                whole(&t.galley),
            )),
            _ => None,
        })
        .unwrap();
    assert!(side.2 && side.0 <= side.1, "cut by the sidebar: {side:?}");
    // With the room before it after it too (Vernon 202).
    assert!(
        side.1 - side.0 >= settings_window::SIDEBAR_NAME_X / 2.0 - 0.5,
        "no room after the sidebar's longest name: {side:?}"
    );
    let out = settings_at(&mut app, &ctx, Tab::QuartzCorrection, (1920.0, 1080.0));
    let titles = galleys(&out)
        .into_iter()
        .filter(|(_, g)| g.text() == "Quartz Correction")
        .count();
    // The sidebar's name and the page's title: no second title over the
    // group.
    assert_eq!(titles, 2, "{}", painted_text(&out));
}

/// Spec test 5, Power Reserve: the line before a run is whole at a
/// narrow pane, in both its forms, and the warning under it is at the
/// same place in each.
#[test]
fn the_power_reserve_line_before_a_run_wraps_and_holds_its_place() {
    let ctx = themed();
    let low_disk = "Only 1.0 GB free where the take is kept";
    let draw = |ready: bool| {
        let out = ctx.run(sized(200.0, 600.0), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                reserve::pane(
                    ui,
                    None,
                    Some((1_000_000_000, 9_000_000_000)),
                    ("Current Position", ""),
                    ready,
                    (false, [true; 3]),
                );
            });
        });
        galleys(&out)
    };
    let set_up =
        "Wind fully, set the position on the Current Position card, then press Start Test.";
    let not_yet = "New Test sets a run up on a clear Bench.";
    let mut at = Vec::new();
    for (ready, words) in [(true, set_up), (false, not_yet)] {
        let drawn = draw(ready);
        let (_, g) = drawn
            .iter()
            .find(|(_, g)| g.text() == words)
            .unwrap_or_else(|| panic!("{words:?} not painted"));
        assert!(whole(g), "{words:?} cut");
        let warning = drawn
            .iter()
            .find(|(_, g)| g.text().starts_with(low_disk))
            .map(|(p, _)| p.y)
            .expect("the low disk warning");
        at.push(warning);
    }
    assert!(at[0] > 0.0);
    assert_eq!(at[0], at[1], "the warning moved");
}

/// Spec test 5, stacked plots: the note naming the plots with no room is
/// whole at a narrow pane, and the plots above leave room for it, so it
/// is painted inside the pane.
#[test]
fn the_stacked_plots_note_wraps_inside_the_pane() {
    let ctx = themed();
    let (w, h) = (200.0, 200.0);
    let out = ctx.run(sized(w, h), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            stacked(ui, [true; 3], (STACKED_MIN_H, false), |_, _, _| {});
        });
    });
    let (pos, g) = galleys(&out)
        .into_iter()
        .find(|(_, g)| g.text().contains("not shown: no room"))
        .unwrap_or_else(|| panic!("no note: {}", painted_text(&out)));
    assert!(whole(&g), "{:?}", g.text());
    assert!(g.rows.len() > 1, "{:?} fits one line at {w}", g.text());
    assert!(
        pos.y + g.size().y <= h,
        "the note runs out of the pane: {pos:?} {:?}",
        g.size()
    );
}

/// Spec test 5, Set Up the Microphone: an input that won't open is said
/// whole, never cut with "…", and the buttons under it stay where they
/// are with nothing said.
#[test]
fn the_sheets_failure_is_said_whole() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.setup_sheet = true;
    app.setup_tried = true;
    let draw = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..3 {
            out = Some(ctx.run(sized(1280.0, 820.0), |ctx| app.setup_sheet_dialog(ctx)));
        }
        out.unwrap()
    };
    let quiet = draw(&mut app);
    let m = recording::open_failure_words(recording::UNPLUGGED_REASON);
    app.message = Some((m.clone(), true));
    let failed = draw(&mut app);
    let (_, g) = galley_of(&failed, &m);
    assert!(whole(&g), "cut: {g:?}");
    assert!(g.rows.len() > 2, "fits two lines: {}", g.rows.len());
    for button in ["Done", "Not Now"] {
        assert_eq!(
            galley_of(&quiet, button).0,
            galley_of(&failed, button).0,
            "{button} moved"
        );
    }
}

/// The page's room on a screen `(w, h)`, at General.
fn page_room(ctx: &egui::Context, screen: (f32, f32)) -> f32 {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let _ = settings_at(&mut app, ctx, Tab::General, screen);
    ctx.data(|d| {
        d.get_temp::<settings_pane::SettingsFit>(egui::Id::new(settings_pane::SETTINGS_FIT))
    })
    .unwrap()
    .room_h
}

/// The Settings window is 860 pt tall at most (#2965): on a 1920 x 1080
/// screen it is 860, and on one 800 high the screen less 64, 736, so the
/// page's room differs by their difference (Vernon 202).
#[test]
fn the_settings_window_is_860_tall_at_most() {
    let ctx = themed();
    let tall = page_room(&ctx, (1920.0, 1080.0));
    let short = page_room(&ctx, (1920.0, 800.0));
    assert!(
        ((tall - short) - (860.0 - 736.0)).abs() < 1.0,
        "{tall} at 1080, {short} at 800"
    );
    // A taller screen gives no more.
    assert!((page_room(&ctx, (2560.0, 1440.0)) - tall).abs() < 1.0);
}

/// Stacked plots in a `w` by `h` region: which are drawn, and the note's
/// bottom (if painted) with the region's.
fn stacked_in(w: f32, h: f32, chip: bool) -> ([bool; 3], Option<f32>, f32) {
    let ctx = themed();
    let mut fit = [false; 3];
    let mut bottom = 0.0;
    let out = ctx.run(sized(w + 40.0, h + 200.0), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(w, h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_height(h);
                    bottom = ui.max_rect().top() + h;
                    fit = stacked(ui, [true; 3], (STACKED_MIN_H, chip), |_, _, _| {});
                },
            );
        });
    });
    let note = galleys(&out)
        .into_iter()
        .find(|(_, g)| g.text().contains("not shown: no room"))
        .map(|(p, g)| p.y + g.size().y);
    (fit, note, bottom)
}

/// With `chip`, the note is words in a chip under the first plot, not a
/// line under the plots, so its wrapped height takes no room from them
/// (Vernon 202): a pane with room for two plots and a one-line note
/// draws two.
#[test]
fn a_chip_note_takes_no_room_from_the_plots() {
    let w = 200.0;
    let ctx = themed();
    let mut h = 0.0;
    let _ = ctx.run(sized(800.0, 800.0), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            h = charts::stacked_h(ui, 2, STACKED_MIN_H) + STACKED_NOTE_H + 1.0;
        });
    });
    let (fit, _, _) = stacked_in(w, h, true);
    assert_eq!(fit, [true, true, false], "at {h}");
    // A line under the plots, wrapped at this width, takes more than
    // one line: there only one fits.
    let (fit, note, _) = stacked_in(w, h, false);
    assert_eq!(fit, [true, false, false], "at {h}");
    assert!(note.is_some());
}

/// The note under stacked plots stays inside the pane at every height,
/// those where a plot is dropped included (Vernon 202).
#[test]
fn the_stacked_note_stays_inside_the_pane_at_every_height() {
    let mut seen = 0;
    for h in 150..=320 {
        let (_, note, bottom) = stacked_in(200.0, h as f32, false);
        if let Some(note) = note {
            seen += 1;
            assert!(
                note <= bottom + 0.01,
                "at {h}: note ends {note}, pane {bottom}"
            );
        }
    }
    assert!(seen > 50, "the note was drawn at {seen} heights");
}
