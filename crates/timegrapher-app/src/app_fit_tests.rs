//! Settings shows its words whole and fits the window (#2965, #3240):
//! warnings wrap, it fills the window as Set Up does, its three tabs keep
//! the pages kept before them, and the other sentences cut with "…" wrap
//! in room kept for them.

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
/// left on: Settings > Stations shows the Automatic Gain row and its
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

/// Spec test 1: the Automatic Gain warning is painted whole on a large
/// screen and on small ones, never cut with "…": on a station's card in
/// one short line, the whole warning in its hover (Walter 236 on #3246).
#[test]
fn the_automatic_gain_warning_is_shown_whole() {
    let ctx = themed();
    for screen in [(2560.0, 1440.0), (1000.0, 800.0), (800.0, 600.0)] {
        let mut app = with_agc();
        // On the station's card, near its top (#3240, S2).
        let out = settings_at(&mut app, &ctx, Tab::Stations, screen);
        let (_, g) = galley_of(&out, AGC_SHORT);
        assert!(whole(&g), "cut at {screen:?}");
        assert_eq!(g.rows.len(), 1, "not one line at {screen:?}: {g:?}");
    }
}

/// Spec test 2 (#2965): on a screen 1080 pt high or more, General
/// doesn't scroll; Stations, with six inputs kept that no station has,
/// draws them all once their list under the cards is open (#3240, S2).
/// Calibres is its table, which scrolls inside itself as a list.
#[test]
fn general_fits_a_1080_screen_and_stations_lists_every_kept_clock() {
    let ctx = themed();
    for screen in [(2560.0, 1440.0), (1920.0, 1080.0)] {
        let mut app = with_agc();
        six_kept(&mut app);
        let _ = settings_at(&mut app, &ctx, Tab::General, screen);
        let fit = ctx
            .data(|d| {
                d.get_temp::<settings_pane::SettingsFit>(egui::Id::new(settings_pane::SETTINGS_FIT))
            })
            .unwrap();
        assert!(
            fit.content_h <= fit.room_h,
            "General scrolls at {screen:?}: {fit:?}"
        );
        assert!(fit.content_h > 100.0, "General drew nothing: {fit:?}");
    }
    let mut app = with_agc();
    six_kept(&mut app);
    let out = settings_at(&mut app, &ctx, Tab::Stations, (2560.0, 1440.0));
    let text = painted_text(&out);
    assert!(
        text.contains("Kept clocks of 6 other microphones ›"),
        "{text}"
    );
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(station_card::OTHER_CLOCKS_OPEN), true));
    let out = settings_at(&mut app, &ctx, Tab::Stations, (2560.0, 1440.0));
    let text = painted_text(&out);
    for i in 1..=6 {
        assert!(text.contains(&format!("USB Microphone {i}")), "{text}");
    }
}

/// #3240 spec test, with #3272's fourth tab: General, Stations,
/// Calibres, Test Plans; each kept under its own key, and the keys of the
/// pages that went open the page their group went to: Quartz
/// Correction's Stations, Watches Folder's General.
#[test]
fn four_tabs_and_the_old_pages_keys_open_their_groups_page() {
    let names: Vec<&str> = settings_window::TABS.iter().map(|t| t.2).collect();
    assert_eq!(names, ["General", "Stations", "Calibres", "Test Plans"]);
    assert_eq!(Tab::from_key("test_plans"), Tab::TestPlans);
    assert_eq!(Tab::from_key("quartz_correction"), Tab::Stations);
    assert_eq!(Tab::from_key("watches_folder"), Tab::General);
    assert_eq!(Tab::from_key("microphone"), Tab::Stations);
    for t in settings_window::TABS {
        assert_eq!(Tab::from_key(t.0.key()), t.0);
    }
    // Kept as a key, the page it opens is drawn: not a blank one.
    let ctx = themed();
    for (key, group) in [
        ("quartz_correction", "Microphone"),
        ("watches_folder", "Watches Folder"),
    ] {
        let mut app = with_agc();
        app.settings_last = Tab::from_key(key);
        app.open_settings(app.settings_last);
        let tab = app.settings_tab.unwrap();
        let out = settings_at(&mut app, &ctx, tab, (1920.0, 1080.0));
        let text = painted_text(&out);
        assert!(text.lines().any(|l| l == group), "{key}: {text}");
    }
    // Stations keeps the level of the one listening; the headphones went
    // to General.
    let mut app = with_agc();
    let text = painted_text(&settings_at(
        &mut app,
        &ctx,
        Tab::Stations,
        (1920.0, 1080.0),
    ));
    assert!(text.lines().any(|l| l == "Level"), "{text}");
    assert!(!text.lines().any(|l| l == "Headphones"), "{text}");
    let text = painted_text(&settings_at(&mut app, &ctx, Tab::General, (1920.0, 1080.0)));
    assert!(text.lines().any(|l| l == "Headphones"), "{text}");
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

/// #3240 spec test: on every tab, Settings fills the window less the
/// inset Set Up keeps ([`theme::inset`]) at 2560 x 1440, 1000 x 700 and
/// 800 x 600.
#[test]
fn settings_fills_the_window_less_set_ups_inset() {
    let ctx = themed();
    for (w, h) in [(2560.0, 1440.0), (1000.0, 700.0), (800.0, 600.0)] {
        for t in settings_window::TABS {
            let mut app = with_agc();
            let _ = settings_at(&mut app, &ctx, t.0, (w, h));
            let rect = ctx
                .memory(|m| m.area_rect(egui::Id::new("settings")))
                .unwrap_or_else(|| panic!("no window at {w}"));
            let want = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))
                .shrink(theme::inset(w));
            assert!(
                (rect.min - want.min).length() < 1.5 && (rect.max - want.max).length() < 1.5,
                "{:?} at {w} x {h}: {rect:?}, not {want:?}",
                t.0
            );
        }
    }
}

/// #3240 spec test: each Position Names tile shows the watch crown up in
/// its own naming, the name whole, with the words under it.
#[test]
fn each_position_names_tile_names_crown_up_in_its_naming() {
    let ctx = themed();
    for (w, h) in [(2560.0, 1440.0), (800.0, 600.0)] {
        let mut app = with_agc();
        let out = settings_at(&mut app, &ctx, Tab::General, (w, h));
        for (name, title, under) in [
            ("Crown Up", "Crown", "Where the crown points"),
            ("3 Up", "Hour Up", "The hour at the top (Witschi)"),
            ("9 Down", "Hour Down", "The hour at the bottom"),
            ("Pendant Up", "Pendant", "Where the pendant points"),
        ] {
            for text in [name, title, under] {
                let (_, g) = galley_of(&out, text);
                assert!(whole(&g) && g.rows.len() == 1, "{text} cut at {w}");
            }
        }
        // Each tile's lit button is crown up's code in its naming.
        let mut lit: Vec<(f32, String)> = galleys(&out)
            .into_iter()
            .filter(|(_, g)| {
                g.job
                    .sections
                    .iter()
                    .all(|s| s.format.color == theme::ON_TEAL)
            })
            .map(|(p, g)| (p.x, g.text().to_string()))
            .collect();
        lit.sort_by(|a, b| a.0.total_cmp(&b.0));
        let lit: Vec<String> = lit.into_iter().map(|l| l.1).collect();
        let want: Vec<String> = (position::Names::ALL.iter())
            .map(|n| Position::CrownUp.code_in(*n).to_string())
            .collect();
        // At 800 the tiles are two across: the second row's are lower down,
        // so compare as sets.
        let (mut a, mut b) = (lit, want);
        a.sort();
        b.sort();
        assert_eq!(a, b, "at {w}");
    }
}

/// A click on a General tile picks it: it alone is ringed, and the app
/// takes it (Vernon 337 on #3243).
#[test]
fn a_tile_clicked_is_picked_and_ringed() {
    let ctx = themed();
    let mut app = with_agc();
    let size = (2560.0, 1440.0);
    let out = settings_at(&mut app, &ctx, Tab::General, size);
    let click = |app: &mut TimegrapherApp, out: &egui::FullOutput, words: &str| {
        let (at, g) = galley_of(out, words);
        let at = at + g.size() / 2.0;
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut last = None;
        for events in [
            vec![egui::Event::PointerMoved(at)],
            vec![press(true)],
            vec![press(false)],
            vec![],
            vec![],
        ] {
            let input = egui::RawInput {
                events,
                ..sized(size.0, size.1)
            };
            last = Some(ctx.run(input, |ctx| app.settings_window(ctx)));
        }
        last.unwrap()
    };
    // The accent rings drawn: one round each group's tile picked.
    let rings = |out: &egui::FullOutput| -> Vec<egui::Rect> {
        let accent = theme::palette(ctx.style().visuals.dark_mode).accent;
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.stroke.color == accent && r.stroke.width > 1.0 => {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect()
    };
    let out = click(&mut app, &out, "Hour Down");
    assert_eq!(app.position_names, position::Names::HourDown);
    let (at, _) = galley_of(&out, "Hour Down");
    let ringed = rings(&out);
    assert_eq!(ringed.len(), 2, "{ringed:?}");
    assert!(
        ringed.iter().any(|r| r.contains(at)),
        "Hour Down isn't ringed"
    );
    let (crown, _) = galley_of(&out, "Crown");
    assert!(
        !ringed.iter().any(|r| r.contains(crown)),
        "Crown still ringed"
    );
    let _ = click(&mut app, &out, "Dark");
    assert_eq!(app.theme, egui::ThemePreference::Dark);
    assert_eq!(
        ctx.options(|o| o.theme_preference),
        egui::ThemePreference::Dark
    );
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

/// #3240 S2 (Hugh 197, issuecomment-7790742573): below two columns,
/// General's one column is at most 1000 pt wide and centred, at 1400 by
/// 900.
#[test]
fn generals_one_column_is_at_most_1000_wide_and_centred() {
    let ctx = themed();
    let mut app = with_agc();
    let (w, h) = (1400.0, 900.0);
    let out = settings_at(&mut app, &ctx, Tab::General, (w, h));
    let mut fill = egui::Color32::TRANSPARENT;
    let _ = ctx.run(sized(w, h), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| fill = theme::panel_fill(ui));
    });
    // The window may still be fading in: a panel's fill is the panel
    // colour times its alpha.
    let same_tint = |c: egui::Color32| {
        let un = |v: u8| f32::from(v) * 255.0 / f32::from(c.a().max(1));
        c.a() > 0
            && (un(c.r()) - f32::from(fill.r())).abs() < 3.0
            && (un(c.g()) - f32::from(fill.g())).abs() < 3.0
            && (un(c.b()) - f32::from(fill.b())).abs() < 3.0
    };
    let panels: Vec<egui::Rect> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if same_tint(r.fill) && r.rect.width() > 300.0 => Some(r.rect),
            _ => None,
        })
        .collect();
    // Two panels show above the fold at 900 high.
    assert!(panels.len() >= 2, "{panels:?}");
    for p in &panels {
        assert!(p.width() <= 1000.0 + 0.5, "{p:?}");
        assert!((p.center().x - w / 2.0).abs() < 2.0, "not centred: {p:?}");
    }
}

/// #3240 S2 (Hugh 197, issuecomment-7793247041): Position Names tiles are
/// each at least the card's own width, four across at 2560 (Hugh 197 on
/// #3246), two across in General's left
/// column at 1600, and no tile's code buttons overlap, wrapped to more
/// rows where their names need it (Hugh 197 on #3254).
#[test]
fn position_names_tiles_are_never_narrower_than_the_card() {
    let ctx = themed();
    for (w, h) in [(1600.0, 1000.0), (2560.0, 1440.0)] {
        let mut app = with_agc();
        let out = settings_at(&mut app, &ctx, Tab::General, (w, h));
        let mut cards: Vec<egui::Pos2> = (galleys(&out).into_iter())
            .filter(|(_, g)| g.text() == "Current Position")
            .map(|(p, _)| p)
            .collect();
        assert_eq!(cards.len(), 4, "at {w}");
        let top = cards.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        cards.retain(|p| (p.y - top).abs() < 1.0);
        cards.sort_by(|a, b| a.x.total_cmp(&b.x));
        if w == 1600.0 {
            assert_eq!(cards.len(), 2, "two across at 1600");
        } else {
            assert_eq!(cards.len(), 4, "four across at {w}");
        }
        for pair in cards.windows(2) {
            assert!(
                pair[1].x - pair[0].x >= POSITION_W,
                "squeezed at {w}: {pair:?}"
            );
        }
        // The code buttons, each tile's six at the lit code's size, wrapped
        // to as many rows as their names need (Hugh 197 on #3254): none
        // overlaps the next on its row.
        let lit = (galleys(&out).into_iter())
            .find(|(_, g)| (g.job.sections.iter()).all(|s| s.format.color == theme::ON_TEAL))
            .and_then(|(_, g)| g.job.sections.first().map(|s| s.format.font_id.clone()))
            .expect("a lit code");
        // The card's own codes line is in the title's quiet ink.
        let quiet = (galleys(&out).into_iter())
            .find(|(_, g)| g.text() == "Current Position")
            .and_then(|(_, g)| g.job.sections.first().map(|s| s.format.color))
            .expect("a title");
        let codes: Vec<egui::Rect> = (galleys(&out).into_iter())
            .filter(|(p, g)| {
                p.y > top
                    && !g.text().is_empty()
                    && (g.job.sections.iter())
                        .all(|s| s.format.font_id == lit && s.format.color != quiet)
            })
            .map(|(p, g)| g.rect.translate(p.to_vec2()))
            .collect();
        assert_eq!(codes.len(), 6 * 4, "every tile's six at {w}: {codes:?}");
        // Each tile's card holds its wrapped rows: its buttons all under
        // the position's name, with the picture's room above them (Vernon
        // 346 on #3254).
        let all = galleys(&out);
        for (title, _) in all.iter().filter(|(_, g)| g.text() == "Current Position") {
            let left = title.x - f32::from(theme::CARD_PADDING);
            let inside = |x: f32| (left..left + POSITION_W).contains(&x);
            let top_row = codes
                .iter()
                .filter(|c| inside(c.center().x) && c.top() > title.y)
                .map(|c| c.top())
                .fold(f32::INFINITY, f32::min);
            let name = all
                .iter()
                .filter(|(p, g)| {
                    inside(p.x)
                        && ["Crown Up", "3 Up", "9 Down", "Pendant Up"].contains(&g.text())
                        && (g.job.sections.iter()).all(|s| s.format.font_id != lit)
                })
                .map(|(p, g)| g.rect.translate(p.to_vec2()))
                .find(|r| r.top() > title.y)
                .unwrap_or_else(|| panic!("the name in the tile at {title:?}, {w}"));
            assert!(name.bottom() < top_row, "{name:?} over {top_row} at {w}");
            // As much room over the rows as the card's title and figure
            // rows have: wrapped rows grow the tile, not eat the picture.
            let room = theme::TITLE_ROW_H + theme::FIGURE_ROW_H + 2.0 * theme::ROW_GAP;
            assert!(top_row - title.y >= room, "{} at {w}", top_row - title.y);
        }
        for a in &codes {
            for b in &codes {
                if a != b && (a.center().y - b.center().y).abs() < 1.0 {
                    assert!(
                        a.right() < b.left() || b.right() < a.left(),
                        "touch at {w}: {a:?} {b:?}"
                    );
                }
            }
        }
    }
}
