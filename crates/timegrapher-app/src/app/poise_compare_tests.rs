use super::*;
use timegrapher_core::library::POISE_TEST_FILE;

/// A library with watch "W" and, where `picked`, W picked in Watches;
/// the app, the base folder and W's takes folder.
fn with_watch(tag: &str, picked: bool) -> (TimegrapherApp, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("otg-app-cmp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let w = lib.add(&library::Watch::new("W")).unwrap();
    let id = lib.find("W").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    if picked {
        app.pick_watch(&id);
    }
    (app, base, w.join(library::TAKES))
}

/// Every text drawn by `draw`, in a window `w` wide.
fn texts_of(
    app: &mut TimegrapherApp,
    w: f32,
    draw: impl Fn(&mut TimegrapherApp, &mut egui::Ui),
) -> Vec<String> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut out = Vec::new();
    for f in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 800.0),
            )),
            time: Some(f as f64),
            ..Default::default()
        };
        let full = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
        });
        out = full
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
    }
    out
}

/// Wind and Compare With are on the toolbar only with a watch picked in
/// Watches (spec section 7).
#[test]
fn wind_and_compare_with_show_only_with_a_watch() {
    let toolbar = |app: &mut TimegrapherApp, ui: &mut egui::Ui| {
        ui.horizontal_wrapped(|ui| app.poise_settings(ui));
    };
    let (mut app, base, _) = with_watch("bar0", false);
    let words = texts_of(&mut app, 2560.0, toolbar);
    assert!(!words.iter().any(|t| t == "Compare With"), "{words:?}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
    let (mut app, base, _) = with_watch("bar1", true);
    let words = texts_of(&mut app, 2560.0, toolbar);
    assert!(words.iter().any(|t| t == "Compare With"), "{words:?}");
    assert!(
        words.iter().any(|t| t == "None"),
        "nothing picked: {words:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A take folder in `takes` named `name`, begun at `utc`, marked as a
/// Dynamic Poise Test run at `wind` (none: kept before Wind was), or not
/// marked at all.
fn take(takes: &Path, name: &str, utc: &str, mark: Option<Option<Wind>>) -> PathBuf {
    let d = takes.join(name);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join(timegrapher_core::take::RECORD),
        format!("{{\"started_utc\": \"{utc}\"}}"),
    )
    .unwrap();
    if let Some(wind) = mark {
        std::fs::write(d.join(POISE_TEST_FILE), Mark::new(wind, None, takes).text()).unwrap();
    }
    d
}

/// Compare With lists the watch's Dynamic Poise tests at the other wind,
/// newest first, with those kept before Wind was at either; a take that
/// is no Dynamic Poise Test never.
#[test]
fn the_list_holds_the_other_wind_only_newest_first() {
    let (mut app, base, takes) = with_watch("list", true);
    let full1 = take(
        &takes,
        "2026-11-01 10.00",
        "2026-11-01T10:00:00Z",
        Some(Some(Wind::FullWind)),
    );
    let down2 = take(
        &takes,
        "2026-11-02 10.00",
        "2026-11-02T10:00:00Z",
        Some(Some(Wind::LetDown)),
    );
    let old3 = take(
        &takes,
        "2026-11-03 10.00",
        "2026-11-03T10:00:00Z",
        Some(None),
    );
    let down4 = take(
        &takes,
        "2026-11-04 10.00",
        "2026-11-04T10:00:00Z",
        Some(Some(Wind::LetDown)),
    );
    take(&takes, "2026-11-05 10.00", "2026-11-05T10:00:00Z", None);
    if let Ok(Some(lib)) = &mut app.library {
        lib.scan();
    }
    let ctx = egui::Context::default();
    let listed = |app: &TimegrapherApp| {
        app.bench
            .test
            .poise_compare
            .listed
            .as_ref()
            .unwrap()
            .1
            .clone()
    };
    app.poise_list(&ctx);
    assert_eq!(
        listed(&app),
        [down4.clone(), old3.clone(), down2.clone()],
        "at Full Wind"
    );
    app.bench.test.poise_compare.let_down = true;
    app.poise_list(&ctx);
    assert_eq!(listed(&app), [old3.clone(), full1.clone()], "at Let Down");
    // A test read with no position measured is never offered (Hugh 79).
    let empty = Other {
        readings: Vec::new(),
        wind_h: None,
        marked: None,
    };
    let st = &mut app.bench.test.poise_compare;
    st.read.insert(old3, Ok(empty));
    let rows: Vec<PathBuf> = st.rows().into_iter().map(|r| r.0).collect();
    assert_eq!(rows, [full1]);
    // Each listed was read for its label: these have no sound, so each
    // can't be read, but none is picked, so none says so (Trevor 165).
    assert!(app.bench.test.poise_compare.picked.is_none());
    assert!(app.message.is_none(), "{:?}", app.message);
    let _ = std::fs::remove_dir_all(&base);
}

/// Compare With, open, stays open when a test it lists is read and left
/// out, having no position measured (#4433).
#[test]
fn the_open_list_stays_when_a_test_is_left_out() {
    let (mut app, base, takes) = with_watch("open", true);
    let [gone, kept] = [1, 2].map(|day| {
        let (name, utc) = (
            format!("2026-11-0{day} 10.00"),
            format!("2026-11-0{day}T10:00:00Z"),
        );
        take(&takes, &name, &utc, Some(Some(Wind::LetDown)))
    });
    if let Ok(Some(lib)) = &mut app.library {
        lib.scan();
    }
    let name = |d: &Path| d.file_name().unwrap().to_string_lossy().into_owned();
    let mut w = crate::app::long_menu_tests::Window::new(Vec2::new(1280.0, 800.0));
    let out = w.pass(&mut |ui| app.poise_settings(ui), vec![]);
    let button = w.shown(&out, "None").unwrap();
    let out = w.click(&mut |ui| app.poise_settings(ui), button);
    assert!(w.shown(&out, &name(&gone)).is_some());
    let empty = Other {
        readings: Vec::new(),
        wind_h: None,
        marked: None,
    };
    app.bench
        .test
        .poise_compare
        .read
        .insert(gone.clone(), Ok(empty));
    let out = w.pass(&mut |ui| app.poise_settings(ui), vec![]);
    assert!(w.shown(&out, &name(&gone)).is_none(), "left out");
    assert!(w.shown(&out, &name(&kept)).is_some(), "still open");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The tests listed are read one at a time, each a whole take's read
/// (Trevor 165 on #2721); one that can't be read says so only once it is
/// picked; and a test picked on one watch is let go when another is.
#[test]
fn the_list_is_read_one_at_a_time_and_kept_to_its_watch() {
    let (mut app, base, takes) = with_watch("queue", true);
    let manifest = toml::to_string(&timegrapher_core::session::Manifest::default()).unwrap();
    let dirs: Vec<PathBuf> = (1..=3)
        .map(|d| {
            let name = format!("2026-11-0{d} 10.00");
            let utc = format!("2026-11-0{d}T10:00:00Z");
            let t = take(&takes, &name, &utc, Some(Some(Wind::LetDown)));
            std::fs::write(t.join(timegrapher_core::take::MANIFEST), &manifest).unwrap();
            t
        })
        .collect();
    if let Ok(Some(lib)) = &mut app.library {
        lib.scan();
    }
    let ctx = egui::Context::default();
    app.poise_list(&ctx);
    let t0 = std::time::Instant::now();
    loop {
        let st = &app.bench.test.poise_compare;
        assert!(st.reading.len() <= 1, "one at a time: {:?}", st.reading);
        if st.read.len() == dirs.len() {
            break;
        }
        assert!(t0.elapsed().as_secs() < 60, "each read in turn");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poise_poll();
        app.poise_list(&ctx);
    }
    // None of them has sound, so none can be read: said only for the
    // one picked, once.
    assert!(app.message.is_none(), "{:?}", app.message);
    app.bench.test.poise_compare.picked = Some(dirs[0].clone());
    app.bench.test.test_ready = Some(NewTake::Poise);
    assert!(app.poise_other(&ctx).is_none());
    let said = app.message.take().expect("the picked test's error");
    assert!(
        said.0.contains("Couldn't read the test to compare with"),
        "{said:?}"
    );
    assert!(app.poise_other(&ctx).is_none());
    assert!(app.message.is_none(), "said once");
    // Another watch picked: the test of the first is let go.
    let id = match &mut app.library {
        Ok(Some(lib)) => {
            lib.add(&library::Watch::new("V")).unwrap();
            lib.find("V").unwrap().watch.id.clone()
        }
        _ => unreachable!(),
    };
    app.pick_watch(&id);
    app.poise_list(&ctx);
    assert!(app.bench.test.poise_compare.picked.is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// The take's mark keeps the test's Wind and the test it was set
/// against, by name beside it; Start Test at Full Wind sets the watch's
/// wind to now, at Let Down leaves it.
#[test]
fn the_mark_keeps_the_wind_and_the_test_set_against() {
    let (mut app, base, takes) = with_watch("mark", true);
    let older = takes.join("2026-11-01 10.00");
    let unwound = app.open_watch().unwrap().watch.full_wind.clone();
    let st = &mut app.bench.test.poise_compare;
    st.let_down = true;
    st.picked = Some(older.clone());
    app.poise_started(true);
    assert_eq!(
        app.open_watch().unwrap().watch.full_wind,
        unwound,
        "Let Down leaves the watch's wind"
    );
    let m = app.poise_mark();
    assert_eq!(m.wind, Some(Wind::LetDown));
    assert_eq!(m.compare_with.as_deref(), Some("2026-11-01 10.00"));
    let wound = app.open_watch().unwrap().watch.full_wind.clone();
    app.bench.test.poise_compare.let_down = false;
    app.poise_started(true);
    assert_eq!(app.poise_mark().wind, Some(Wind::FullWind));
    assert_ne!(
        app.open_watch().unwrap().watch.full_wind,
        wound,
        "Full Wind sets the watch's wind"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// `readings`' upright positions at amplitude `amp` (a degree or so
/// apart), with the rate of a heavy spot `u` (s/d at a small swing)
/// hanging lowest with `deg` at the top, each with a ±.
fn waved(readings: &[Reading], amp: f64, u: f64, deg: f64) -> Vec<Reading> {
    use timegrapher_core::confidence::{Confidence, Reading as Pm};
    use timegrapher_core::poise::amplitude_factor;
    let pm = |se| Pm {
        se: Some(se),
        no_pm: None,
    };
    readings
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut r = r.clone();
            let top = r.position.top_deg().unwrap();
            let a = amp + (i % 3) as f64 - 1.0;
            let m = &mut r.measurement;
            m.rate_s_per_day = Some(5.0 + amplitude_factor(a) * u * (top - deg).to_radians().cos());
            m.amplitude_deg = Some(a);
            m.confidence = Some(Confidence {
                rate: pm(0.3),
                amplitude: pm(1.0),
                beat_error: Pm {
                    se: None,
                    no_pm: None,
                },
                rate_pool_values: 0,
            });
            r
        })
        .collect()
}

/// The pane's body drawn `w` wide with `this` kept and `compared`: its
/// shapes, and the rect drawn in.
fn body(
    (w, info): (f32, bool),
    this: &[Reading],
    compared: &Compared,
) -> (Vec<egui::epaint::ClippedShape>, egui::Rect) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, 900.0));
    let mut shapes = Vec::new();
    for f in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            time: Some(f as f64),
            ..Default::default()
        };
        let full = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                poise_body(
                    ui,
                    (None, None, None),
                    (Some(this), &[], true),
                    None,
                    // At 1920 all three views, as Walter 99 saw them.
                    ([true, true, w == 1920.0], info, None),
                    ((20.0, 60.0), Some(compared), false),
                );
            });
        });
        shapes = full.shapes;
    }
    (shapes, rect)
}

/// The widths the pane is drawn at, with Info open or not: at 1920 both,
/// since the Dial is laid out apart (Walter 99 on #2721).
const SIZES: [(f32, bool); 5] = [
    (2560.0, true),
    (1920.0, true),
    (1920.0, false),
    (1000.0, false),
    (800.0, false),
];

/// A kept test whose mark names the test it was set against reopens
/// with that test read and the two drawn together: one line per wave,
/// low amplitude first, core's answer in the heavy spot's row, both
/// amplitude ranges heading the table, and no Fastest names (spec
/// sections 1, 2 and 7).
#[test]
fn a_kept_test_reopens_with_its_comparison_drawn() {
    // One stop is enough to open a take: the eight drawn are made from it.
    let first = &guided::Kind::Poise.order()[..1];
    let (mut app, base) = crate::app::poise_tests::saved_and_opened("cmp2672", first);
    let take = app.take_on_show().expect("opened");
    let ctx = egui::Context::default();
    assert!(app.poise_other(&ctx).is_none(), "no test named in its mark");
    let takes = take.parent().unwrap().to_path_buf();
    let fuller = takes.join("fuller");
    let mark = Mark::new(Some(Wind::LetDown), Some(&fuller), &takes);
    std::fs::write(take.join(POISE_TEST_FILE), mark.text()).unwrap();
    marked_read_back(&mut app, &ctx, &take);
    // Not read yet, so read now: a folder that is no take says why.
    assert!(app.poise_other(&ctx).is_none());
    assert!(
        matches!(app.bench.test.poise_compare.read.get(&fuller), Some(Err(_))),
        "{:?}",
        app.bench.test.poise_compare.read.get(&fuller)
    );
    let one = app.free_table(&ctx).expect("a table").upright.0;
    let stop = one.first().expect("its stop");
    let kept: Vec<Reading> = timegrapher_core::session::Position::UPRIGHT
        .iter()
        .map(|&p| Reading {
            position: p,
            ..stop.clone()
        })
        .collect();
    a_stopped_test_is_not_offered(&mut app, &takes, stop);
    let full = waved(&kept, 280.0, 20.0, 45.0);
    let other = Other {
        readings: full.clone(),
        // Walter 99's case: a test marked Full Wind with no hours.
        wind_h: None,
        marked: Some(Wind::FullWind),
    };
    app.bench.test.poise_compare.read.insert(fuller, Ok(other));
    let got = app
        .poise_other(&ctx)
        .expect("set against the test its mark names");
    assert_eq!(got.readings.len(), 8);
    // The two drawn: the one on show let down, the other fuller.
    let low = waved(&kept, 170.0, 20.0, 45.0);
    let c = compared(&low, (None, Some(Wind::LetDown)), Some(got)).unwrap();
    assert!(!c.this_full);
    assert!(
        c.comparison
            .text
            .starts_with("Full wind at 280° against let down at 170°. "),
        "each named by its mark: {}",
        c.comparison.text
    );
    let [(_, place), (_, answer)] = c.comparison.heavy_rows();
    assert_eq!(answer, "one heavy spot fits both waves");
    for (w, info) in SIZES {
        let (shapes, rect) = body((w, info), &low, &c);
        let words: Vec<String> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        // Drawn first, so a failing width can be seen.
        if let Ok(dir) = std::env::var("SHOT_DIR") {
            let svg = crate::export::svg(&shapes, rect, theme::palette(false).card);
            std::fs::write(format!("{dir}/poise-compare-{w}-{info}.svg"), svg).unwrap();
        }
        let lines: Vec<&String> = words.iter().filter(|t| t.starts_with("At ")).collect();
        assert_eq!(lines.len(), 2, "{w}: {words:?}");
        assert!(
            lines[0].starts_with("At 169–171°: "),
            "{w}: low first: {lines:?}"
        );
        assert!(lines[1].starts_with("At 279–281°: "), "{w}: {lines:?}");
        // Core's two rows, whole, in a box over the pictures, inside
        // the pane: clear of both waves at every width (Walter 99).
        for t in [&place, &answer, &"Two Amplitudes".to_string()] {
            assert!(words.contains(t), "{w}: {t} in {words:?}");
        }
        facts_over_the_plot(&shapes, w, [&place, &answer]);
        means_cover_no_point(&shapes, w);
        assert!(words.contains(&"169–171°".to_string()), "{w}: {words:?}");
        // Each stop's row holds its figures, found by the name the
        // one-test table gives it (#2128): Crown Down's rate in each test.
        for r in [&low, &full] {
            let t = guided::table(r, guided::Kind::Poise);
            let row = t
                .rows
                .iter()
                .find(|r| r.0 == "Crown Down (9H)")
                .expect("9H");
            let rate = guided::signed(row.1, RATE);
            assert!(words.contains(&rate), "{w}: {rate} in {words:?}");
        }
        assert!(
            !words.iter().any(|t| t.starts_with("Fastest")),
            "{w}: {words:?}"
        );
        // Info, open at the widest, has core's whole comparison.
        if info {
            let info = &c.comparison.text;
            assert!(words.iter().any(|t| t.contains(info.as_str())), "{info}");
        }
    }
    this_fuller_is_drawn_hollow_on_one_scale(&low, &full);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take being read for Compare With or a trial, its sound open off the
/// window's thread, can't be moved or deleted, nor the Watches folder
/// holding it moved, till the read lets go of it (Felix 132 on #2721).
#[test]
fn a_take_being_read_for_the_list_waits_to_be_moved() {
    let (mut app, base, takes) = with_watch("open", true);
    let kept = take(&takes, "2026-11-01 10.00", "2026-11-01T10:00:00Z", None);
    let root = app.library_root().unwrap();
    let opened = app.bench.test.poise_compare.open.open(vec![kept.clone()]);
    assert_eq!(
        app.take_busy(&kept, false).as_deref(),
        Some(
            "This take is being read for the Dynamic Poise test. Wait for it to finish, then \
             try again."
        )
    );
    // It ends by itself: a move asked for meanwhile waits for it (#3311).
    assert!(app.take_refusal(&kept, false).is_some_and(|b| b.ends));
    let waits = Some(super::super::library_folder::POISE_READING_INSIDE);
    assert_eq!(app.move_wait(&root), waits);
    app.library_action(settings_window::LibraryAction::Move);
    assert!(!app.picking(), "no folder asked for");
    assert_eq!(app.move_refusal(), waits);
    // Another take isn't held by it.
    assert_eq!(app.take_busy(&takes.join("2026-11-02 10.00"), false), None);
    drop(opened);
    assert_eq!(app.take_busy(&kept, false), None);
    assert_eq!(app.move_wait(&root), None);
    // A real read holds the take only till its thread ends, whatever
    // the read finds.
    let m = toml::to_string(&timegrapher_core::session::Manifest::default()).unwrap();
    std::fs::write(kept.join(timegrapher_core::take::MANIFEST), m).unwrap();
    let ctx = egui::Context::default();
    app.poise_read(&ctx, kept.clone());
    let t0 = std::time::Instant::now();
    while app.poise_reading_under(&kept) {
        assert!(t0.elapsed().as_secs() < 30, "the read let go");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(app.take_busy(&kept, false), None);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take read for Compare With in the Dynamic Poise pane is read at its
/// own beat rate, never the Bench's, and, of the same watch, at the lift
/// on show, so both tests' amplitudes rest on one lift; of another watch,
/// at its own lift (#2879, Norm 144 on #2909). Its file keeping 49° and
/// the Bench another beat rate: its stops are the figures its own table
/// shows at the lift on show.
#[test]
fn a_take_compared_with_is_read_at_its_own_beat_rate_and_the_lift_on_show() {
    let stops = &guided::Kind::Poise.order()[..3];
    let (mut app, base) = crate::app::poise_tests::saved_and_opened("cmp2879", stops);
    let take = app.take_on_show().expect("opened");
    let ctx = egui::Context::default();
    let own = app.free_table(&ctx).expect("a table").upright.0;
    assert_eq!(own.len(), stops.len(), "{own:?}");
    crate::app::poise_tests::keep_watch_and_lift(&take, "W", 49.0);
    assert_ne!(app.bench.take.lift_deg, 49.0, "another lift on show");
    assert_ne!(app.bench.take.bph, Some(21_600));
    app.bench.take.bph = Some(21_600);
    let read = |app: &mut TimegrapherApp, watch: &str| {
        app.bench.take.watch = watch.into();
        app.poise_read(&ctx, take.clone());
        let t0 = std::time::Instant::now();
        while !app.bench.test.poise_compare.read.contains_key(&take) {
            assert!(t0.elapsed().as_secs() < 300, "read in time");
            std::thread::sleep(std::time::Duration::from_millis(10));
            app.poise_poll();
        }
        let read = app.bench.test.poise_compare.read.remove(&take).unwrap();
        read.expect("the take reads").readings
    };
    let figures = |rs: &[Reading]| {
        rs.iter()
            .map(|r| {
                let m = &r.measurement;
                (
                    r.position,
                    m.rate_s_per_day.map(f64::to_bits),
                    m.amplitude_deg.map(f64::to_bits),
                    m.beat_error().map(f64::to_bits),
                )
            })
            .collect::<Vec<_>>()
    };
    // The same watch: at the lift on show, its own beat rate.
    assert_eq!(figures(&read(&mut app, "W")), figures(&own));
    // Another watch: its own lift, so other amplitudes.
    let other = read(&mut app, "Another");
    let amplitudes =
        |rs: &[Reading]| -> Vec<_> { rs.iter().map(|r| r.measurement.amplitude_deg).collect() };
    assert_ne!(amplitudes(&other), amplitudes(&own));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Every circle drawn in the plot, the fuller test's (hollow, on the
/// card's colour) apart from the other's: the plot by its hour axis, the
/// two "12H" names lowest down, and its "s/d" unit, the lowest.
fn plot_circles(shapes: &[egui::epaint::ClippedShape]) -> (Vec<f32>, Vec<f32>, (f32, f32)) {
    let text_at = |want: &str| -> Vec<egui::Rect> {
        shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == want => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .collect()
    };
    let twelve = text_at("12H");
    let axis_y = twelve.iter().map(|r| r.top()).fold(f32::MIN, f32::max);
    // The end labels hang inside the plot from its edges (Hugh 197 on
    // #3254): the plot runs from the left one's left to the right one's
    // right.
    let ends: Vec<&egui::Rect> = twelve
        .iter()
        .filter(|r| (r.top() - axis_y).abs() < 1.0)
        .collect();
    let left = ends.iter().map(|r| r.left()).fold(f32::MAX, f32::min) - 1.0;
    let right = ends.iter().map(|r| r.right()).fold(f32::MIN, f32::max) + 1.0;
    let top = text_at("s/d")
        .iter()
        .map(|r| r.top())
        .fold(f32::MIN, f32::max);
    let card = theme::palette(false).card;
    let (mut hollow, mut filled) = (Vec::new(), Vec::new());
    for s in shapes {
        if let egui::Shape::Circle(c) = &s.shape {
            if (left..=right).contains(&c.center.x) && c.center.y > top {
                if c.fill == card || c.fill == theme::palette(true).card {
                    hollow.push(c.center.y);
                } else {
                    filled.push(c.center.y);
                }
            }
        }
    }
    (hollow, filled, (top, axis_y))
}

/// The test on show the fuller of the two (Trevor 165 on #2721): its
/// line second, its points hollow, the table's low group the other's;
/// and one rate scale that holds both waves, the fuller's far faster.
fn this_fuller_is_drawn_hollow_on_one_scale(low: &[Reading], full: &[Reading]) {
    let faster: Vec<Reading> = full
        .iter()
        .map(|r| {
            let mut r = r.clone();
            r.measurement.rate_s_per_day = r.measurement.rate_s_per_day.map(|v| v + 40.0);
            r
        })
        .collect();
    let other = Other {
        readings: low.to_vec(),
        wind_h: None,
        marked: Some(Wind::LetDown),
    };
    let c = compared(&faster, (Some(0.0), Some(Wind::FullWind)), Some(other)).unwrap();
    assert!(c.this_full);
    let [l, h] = c.low_high(&faster);
    assert_eq!(
        (l.as_ptr(), h.as_ptr()),
        (c.other.readings.as_ptr(), faster.as_ptr())
    );
    let (shapes, _) = body((2560.0, true), &faster, &c);
    let words: Vec<String> = shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    let lines: Vec<&String> = words.iter().filter(|t| t.starts_with("At ")).collect();
    assert!(
        lines[0].starts_with("At 169–171°: "),
        "low first: {lines:?}"
    );
    assert!(lines[1].starts_with("At 279–281°: "), "{lines:?}");
    let (hollow, filled, (top, bottom)) = plot_circles(&shapes);
    // Eight points, 12H at both ends, each wave.
    assert_eq!(
        (hollow.len(), filled.len()),
        (9, 9),
        "{hollow:?} {filled:?}"
    );
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    assert!(
        mean(&hollow) + 50.0 < mean(&filled),
        "the fuller, faster test hollow: {hollow:?} over {filled:?}"
    );
    for y in hollow.iter().chain(&filled) {
        assert!(
            (top..=bottom).contains(y),
            "inside the plot: {y} in {top}..{bottom}"
        );
    }
}

/// Core's two rows over the plot, inside the pane `w` wide (Walter 99 on
/// #2721): above the plot's "s/d", the lowest, since the table's are
/// over it.
fn facts_over_the_plot(shapes: &[egui::epaint::ClippedShape], w: f32, rows: [&String; 2]) {
    let at = |want: &str| -> Vec<egui::Rect> {
        shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == want => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .collect()
    };
    let plot_top = at("s/d").iter().map(|r| r.top()).fold(f32::MIN, f32::max);
    for t in rows {
        let r = at(t)[0];
        assert!(
            r.bottom() < plot_top,
            "{w}: {t} at {r:?}, plot at {plot_top}"
        );
        assert!(r.right() <= w, "{w}: {t} at {r:?}");
    }
}

/// No mean's name covers or touches a point: its dot clear of the name's
/// backing, with a gap as wide (Walter 99 on #2721: at 1920 two Dial
/// names hid hollow points).
fn means_cover_no_point(shapes: &[egui::epaint::ClippedShape], w: f32) {
    let names: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("Average ") => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .collect();
    assert!(!names.is_empty(), "{w}: the means are named");
    for s in shapes {
        // The points' dots, not the dial's rings.
        if let egui::Shape::Circle(c) = &s.shape {
            if c.radius > 5.0 {
                continue;
            }
            for r in &names {
                // Its dot clear of the name's backing, with a gap.
                assert!(
                    !r.expand(c.radius + 2.0 * 2.0).contains(c.center),
                    "{w}: a point at {:?} under a mean's name at {r:?}",
                    c.center
                );
            }
        }
    }
}

/// The take on show, marked Let Down, is named by its mark's Wind; and a
/// real read of it brings that Wind back with its readings (Trevor 165 on
/// #2721).
fn marked_read_back(app: &mut TimegrapherApp, ctx: &egui::Context, take: &Path) {
    assert_eq!(app.poise_marked(), Some(Wind::LetDown));
    app.poise_read(ctx, take.to_path_buf());
    // Held while its whole sound is read, let go once it is in.
    assert!(app.poise_reading_under(take), "the take held");
    let t0 = std::time::Instant::now();
    while !app.bench.test.poise_compare.read.contains_key(take) {
        assert!(t0.elapsed().as_secs() < 60, "read in time");
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.poise_poll();
    }
    assert!(!app.poise_reading_under(take), "let go once read");
    let read = app.bench.test.poise_compare.read.remove(take).unwrap();
    let other = read.expect("the take reads");
    assert!(!other.readings.is_empty());
    assert_eq!(other.marked, Some(Wind::LetDown));
}

/// The test running is named by the Wind it was started at, Full Wind or
/// Let Down (Trevor 165 on #2721).
#[test]
fn the_test_running_is_named_by_its_wind() {
    let (mut app, base, _) = with_watch("marked", true);
    app.bench.test.guided = Some(guided::Test::poise());
    app.poise_started(true);
    assert_eq!(app.poise_marked(), Some(Wind::FullWind));
    app.bench.test.poise_compare.let_down = true;
    app.poise_started(true);
    assert_eq!(app.poise_marked(), Some(Wind::LetDown));
    let _ = std::fs::remove_dir_all(&base);
}

/// A stopped test whose one reading is no upright position: "0
/// positions", so never offered (Walter 99 on #2721).
fn a_stopped_test_is_not_offered(app: &mut TimegrapherApp, takes: &Path, stop: &Reading) {
    let flat = Other {
        readings: vec![Reading {
            position: timegrapher_core::session::Position::CH,
            ..stop.clone()
        }],
        wind_h: None,
        marked: None,
    };
    let st = &mut app.bench.test.poise_compare;
    let stopped = takes.join("stopped");
    st.read.insert(stopped.clone(), Ok(flat));
    st.listed = Some(((String::new(), false, Vec::new()), vec![stopped.clone()]));
    assert!(st.labels(&stopped)[0].contains(" · 0 positions"));
    assert!(st.rows().is_empty());
    st.listed = None;
}

/// A plan's Dynamic Poise takes nothing from its pane: Wind at Let Down and
/// a test picked in Compare With there, its take is marked with neither,
/// and the pane keeps both (#3705).
#[test]
fn a_plans_dynamic_poise_takes_no_wind_from_its_pane() {
    use crate::app::plan_run::tests::{bench, T0};
    use timegrapher_core::plan::{Plan, Step};
    let plan = Plan {
        name: "Poise".into(),
        steps: vec![Step::dynamic_poise()],
    };
    let mut b = bench("poise-own", &[plan]);
    b.app.bench.test.poise_compare.let_down = true;
    b.app.bench.test.poise_compare.picked = Some(b.watch_dir.join("another"));
    b.app.start_plan_at(T0);
    b.until(T0, "the poise test began", |a| a.guided_running());
    let mark = b.app.poise_mark();
    assert_eq!((mark.wind, mark.compare_with), (None, None));
    let st = &b.app.bench.test.poise_compare;
    assert!(st.let_down && st.picked.is_some(), "the pane's own stay");
}

/// A mask saved in the take compared with, once it is read or while it is,
/// and another lift on show, are in the next comparison (#4028, #2915).
#[test]
fn a_take_compared_with_is_read_again_once_changed() {
    let stops = &guided::Kind::Poise.order()[..3];
    let (mut app, base) = crate::app::poise_tests::saved_and_opened("read-again", stops);
    let take = app.take_on_show().expect("opened");
    crate::app::poise_tests::keep_watch_and_lift(&take, "W", 49.0);
    app.bench.take.watch = "W".into();
    let ctx = egui::Context::default();
    let land = |app: &mut TimegrapherApp| {
        app.poise_read(&ctx, take.clone());
        let began = std::time::Instant::now();
        while !app.bench.test.poise_compare.read.contains_key(&take) {
            assert!(began.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poise_poll();
        }
        let read = &app.bench.test.poise_compare.read[&take];
        let m = &read.as_ref().unwrap().readings[0].measurement;
        (m.masked_s, m.amplitude_deg.unwrap())
    };
    let (masked, amplitude) = land(&mut app);
    assert_eq!(masked, 0.0);
    let text = std::fs::read_to_string(take.join(timegrapher_core::take::MANIFEST)).unwrap();
    let m: timegrapher_core::session::Manifest = toml::from_str(&text).unwrap();
    let at = m.recordings[0].start_s.unwrap_or(0.0);
    app.mask(at + 2.0, at + 7.0);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    let near = |masked: f64, want: f64| assert!((masked - want).abs() < 0.1, "{masked}");
    near(land(&mut app).0, 5.0);
    // While it is read.
    app.bench.test.poise_compare.read.clear();
    app.poise_read(&ctx, take.clone());
    app.mask(at + 7.0, at + 9.0);
    app.save_marks();
    land(&mut app);
    near(land(&mut app).0, 7.0);
    app.set_lift(app.bench.take.lift_deg - 7.0);
    let now = land(&mut app).1;
    assert!(now < amplitude - 10.0, "{now} from {amplitude}");
    // Another watch on the Bench, the lift the same: at the take's own.
    app.bench.take.watch = "Another".into();
    let own = land(&mut app).1;
    assert!(own > now + 10.0, "{own} from {now}");
    // Damaged, then damaged again: each is said.
    app.bench.test.guided = None;
    app.bench.recording.live = None;
    app.bench.test.test_ready = Some(NewTake::Poise);
    app.bench.test.poise_compare.picked = Some(take.clone());
    for bad in ["not a session file", "nor is this, longer"] {
        std::fs::write(take.join(timegrapher_core::take::MANIFEST), bad).unwrap();
        app.message = None;
        for _ in 0..2 {
            assert!(app.poise_other(&ctx).is_none());
        }
        assert!(app.message.is_some(), "{bad}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A test compared with, an hour's file gone from its middle: its positions
/// up to there are read, none after it on another's sound (#4254).
#[test]
fn a_test_compared_with_shows_no_position_after_an_hour_gone() {
    let base = std::env::temp_dir().join(format!("tg-app-hour-compared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (dir, mut m, _) = crate::app::positions_tests::four_hours(&base);
    for (e, code) in m.recordings.iter_mut().zip(["CU", "CD", "CL", "CR"]) {
        e.position = Some(code.into());
    }
    let file = dir.join(timegrapher_core::take::MANIFEST);
    std::fs::write(file, toml::to_string(&m).unwrap()).unwrap();
    std::fs::remove_file(dir.join("audio-002.flac")).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.poise_read(&egui::Context::default(), dir.clone());
    let t0 = std::time::Instant::now();
    while !app.bench.test.poise_compare.read.contains_key(&dir) {
        assert!(t0.elapsed().as_secs() < 300, "read in time");
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.poise_poll();
    }
    let read = app.bench.test.poise_compare.read.remove(&dir).unwrap();
    let rates: Vec<_> = (read.expect("the take reads").readings.iter())
        .filter_map(|r| Some((r.position.common(), r.measurement.rate_s_per_day?.round())))
        .collect();
    assert_eq!(rates, [("CU", 5.0)]);
    // Its results read again, as a moved test's row in Watches is: why not.
    let m = library::manifest_of(&dir).unwrap();
    let settings = library::own_settings(&m).unwrap();
    let why = crate::app::test_read::read_saved(&dir, &m, &settings).err();
    assert!(why.is_some_and(|w| w.contains("sound is gone before this position's end")));
    let _ = std::fs::remove_dir_all(&base);
}
