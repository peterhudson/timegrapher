//! The watch's wind on the Listen card and in its takes (#1665, #1915).

use super::super::tests::{
    append_save_test_second, painted_text, queued_capture, save_failure_fixture,
};
use super::*;

/// An app with a library holding the watch `name`, picked, in `base`.
fn with_watch(tag: &str, name: &str) -> (TimegrapherApp, PathBuf) {
    let base = std::env::temp_dir().join(format!("tg-app-wind-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new(name)).unwrap();
    let id = lib.find(name).unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&id);
    (app, base)
}

/// The Wind menu sets the watch's full wind, kept with it in Watches,
/// and Not Given clears it: the field says so to a tenth.
#[test]
fn the_set_menu_sets_and_clears_the_watchs_wind() {
    let (mut app, base) = with_watch("set", "Pepsi");
    assert_eq!(app.wind_field().words.value, "Not given");
    assert!(app.wind_field().settable);
    app.pick_wind(WindPick::HoursAgo(2.0));
    assert_eq!(app.wind_field().words.value, "Full 2.0 h ago");
    let kept = app.open_watch().unwrap().watch.full_wind.clone();
    assert!(
        kept.as_deref().is_some_and(|t| t.ends_with('Z')),
        "{kept:?}"
    );
    // Kept in Watches: read again from the folder.
    let root = base.join("Timegrapher Data");
    let again = library::Library::read(&root).unwrap();
    assert_eq!(again.find("Pepsi").unwrap().watch.full_wind, kept);
    app.pick_wind(WindPick::Now);
    assert_eq!(app.wind_field().words.value, "Full 0.0 h ago");
    app.pick_wind(WindPick::NotGiven);
    assert_eq!(app.wind_field().words.value, "Not given");
    assert_eq!(app.open_watch().unwrap().watch.full_wind, None);
    let _ = std::fs::remove_dir_all(&base);
}

/// On a Quick Listen the wind lasts for the session, and picking a watch
/// lets it go for the watch's own.
#[test]
fn a_quick_listens_wind_lasts_until_a_watch_is_picked() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_wind(WindPick::HoursAgo(5.0));
    assert_eq!(app.wind_field().words.value, "Full 5.0 h ago");
    app.forget_quick_wind();
    assert_eq!(app.wind_field().words.value, "Not given");
}

/// A take is saved with its hours from full wind to its start, to a
/// tenth, in every entry; with no wind given, with none.
#[test]
fn a_take_saves_its_hours_since_full_wind() {
    let (mut app, base) = save_failure_fixture("wind");
    app.pick_wind(WindPick::HoursAgo(3.04));
    let m = app.take_manifest();
    assert!(!m.recordings.is_empty());
    assert!(
        m.recordings.iter().all(|r| r.wind_h == Some(3.0)),
        "{:?}",
        m.recordings
    );
    app.pick_wind(WindPick::NotGiven);
    assert!(app
        .take_manifest()
        .recordings
        .iter()
        .all(|r| r.wind_h.is_none()));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// Start on the Positions Test's full-wind step, and on the Power Reserve
/// Test, sets Full Wind Now by itself (Peter, 14 Nov). A Start that
/// begins its take sets it at the take's start, so the take is saved at
/// full wind; one on a take already listening leaves that take none
/// (Norm on #1947: see below).
#[test]
fn start_at_full_wind_sets_full_wind_now() {
    // A Power Reserve Test's Start begins its take.
    let (mut app, base) = save_failure_fixture("wind-start");
    app.pick_wind(WindPick::HoursAgo(30.0));
    app.begin_reserve();
    assert_eq!(app.wind_field().words.value, "Began 0.0 h after full");
    // Its readings are saved at full wind.
    assert!(app
        .take_manifest()
        .recordings
        .iter()
        .all(|r| r.wind_h == Some(0.0)));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);

    // The Positions Test's full-wind step: the watch's full wind is now.
    let (mut app, base) = save_failure_fixture("wind-start-positions");
    let _tx = queued_capture(&mut app, &base);
    app.pick_wind(WindPick::HoursAgo(30.0));
    app.start_guided(None);
    assert!(app.bench.test.guided.is_some(), "{:?}", app.message);
    assert!(guided::unix_now() - app.wound_unix().unwrap() < 5.0);
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);

    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_wind(WindPick::HoursAgo(30.0));
    app.begin_reserve();
    assert_eq!(app.wind_field().words.value, "Full 0.0 h ago");
}

/// A copy of the app that may only read the Watches folder sets no wind
/// there, from the card or by Set Wind, and says why (#3944); a take
/// opened from outside that folder still takes it.
#[test]
fn wind_is_never_written_into_a_folder_only_read() {
    let (mut app, base) = with_watch("only-read", "Yacht-Master");
    let root = app.library_root().unwrap();
    let inside = root
        .join(library::UNSORTED)
        .join(library::TAKES)
        .join("Theirs");
    let outside = base.join("From a USB Stick");
    let toml = "[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    for take in [&inside, &outside] {
        std::fs::create_dir_all(take).unwrap();
        std::fs::write(take.join(MANIFEST), toml).unwrap();
    }
    let why = "Another copy of the app has it open";
    if let Ok(Some(l)) = &mut app.library {
        l.read_only = Some(why.into());
    }
    let text = |take: &Path| std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    app.bench.keeping.opened_path = inside.display().to_string();
    app.bench.session.analyse();
    app.pick_wind(WindPick::HoursBefore(14.0));
    assert_eq!(text(&inside), toml, "from the card");
    let said = |app: &TimegrapherApp| app.message.as_ref().is_some_and(|m| m.0.contains(why));
    assert!(said(&app), "{:?}", app.message);
    app.message = None;
    app.set_take_wind(&inside, Some(14.0));
    assert_eq!(text(&inside), toml, "from Watches");
    assert!(said(&app), "{:?}", app.message);

    app.bench.keeping.opened_path = outside.display().to_string();
    app.pick_wind(WindPick::HoursBefore(14.0));
    assert!(
        text(&outside).contains("wind_h = 14.0"),
        "{}",
        text(&outside)
    );
    let _ = std::fs::remove_dir_all(base);
}

/// A take on show, a reopened 24 hour half among them, shows its own wind
/// in the Wind field, set there from its start (Hugh on #1947), or by Set
/// Wind, written into its session file; never while it's being kept.
#[test]
fn a_take_on_show_shows_its_own_wind() {
    let (mut app, base) = with_watch("shown", "Yacht-Master");
    app.pick_wind(WindPick::Now);
    let take = base.join("24h half");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "[[recording]]\nfile = \".\"\nposition = \"DU\"\nwind_h = 24.2\n\n\
         [[recording]]\nfile = \".\"\nposition = \"DD\"\nwind_h = 24.2\n",
    )
    .unwrap();
    app.bench.keeping.opened_path = take.display().to_string();
    app.bench.session.analyse();
    assert_eq!(app.wind_field().words.value, "Began 24.2 h after full");
    assert!(
        app.wind_field().settable,
        "set from the card, from Start (Hugh)"
    );
    // On show, Set Wind in Watches writes it too: each write to a take
    // opened edits its file in place (Felix on #1947).
    app.set_take_wind(&take, None);
    assert!(!std::fs::read_to_string(take.join(MANIFEST))
        .unwrap()
        .contains("wind_h"));
    app.set_take_wind(&take, Some(1.25));
    assert_eq!(app.wind_field().words.value, "Began 1.3 h after full");
    // From the card, counted from its start, into its session file.
    app.pick_wind(WindPick::HoursBefore(30.0));
    assert_eq!(app.wind_field().words.value, "Began 30.0 h after full");
    let (m, _) = read_manifest(&take).unwrap().unwrap();
    assert_eq!(timegrapher_core::full_wind::take_wind_h(&m), Some(30.0));
    // The take's next write, its masks saved, keeps it (Felix's guard).
    app.bench.take.masked = vec![(1.0, 2.0)];
    app.save_marks();
    let text = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    assert!(text.contains("masked"), "{text}");
    let (m, _) = read_manifest(&take).unwrap().unwrap();
    assert_eq!(timegrapher_core::full_wind::take_wind_h(&m), Some(30.0));
    // While its analysis is being kept, its session file is about to be
    // replaced: the card's write is refused, as Set Wind's is (Felix).
    app.bench.keeping.take_keep = Some((
        take.clone(),
        String::new(),
        AnalysisSave {
            rx: std::sync::mpsc::channel().1,
            progress: Default::default(),
            cancel: Default::default(),
            total_s: 1.0,
        },
    ));
    let before = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    app.pick_wind(WindPick::AtStart);
    assert_eq!(
        std::fs::read_to_string(take.join(MANIFEST)).unwrap(),
        before
    );
    assert!(app
        .message
        .as_ref()
        .is_some_and(|(m, e)| *e && m.contains("being removed")));
    app.bench.keeping.take_keep = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// A 24 hour half opened gives one wind: its results' heading, comparison
/// and exports take its take's, set on the card or in Watches, and the
/// test's own only where the take has none (#1990).
#[test]
fn an_opened_24_hour_half_has_its_takes_wind() {
    let (mut app, base) = with_watch("half-wind", "Yacht-Master");
    let take = base.join("24h half");
    std::fs::create_dir_all(&take).unwrap();
    let toml = |wind: &str| format!("[[recording]]\nfile = \".\"\nposition = \"DU\"\n{wind}");
    std::fs::write(take.join(MANIFEST), toml("wind_h = 24.2\n")).unwrap();
    let full = plan_run::tests::full_wind(0.0);
    let half = guided::FullWind {
        wind_h: Some(24.1),
        against: Some(Box::new(full.clone())),
        ..full
    };
    std::fs::write(take.join(guided::RESULTS_FILE), half.to_json()).unwrap();
    app.bench.keeping.opened_path = take.display().to_string();
    app.bench.session.analyse();
    app.load_saved_test(&take);
    let wind = |app: &TimegrapherApp| app.positions_saved().unwrap().wind_h;
    assert_eq!(wind(&app), Some(24.2));
    app.pick_wind(WindPick::HoursBefore(30.0));
    assert_eq!(wind(&app), Some(30.0));
    app.pick_wind(WindPick::NotGiven);
    assert_eq!(wind(&app), Some(24.1));
    // A full-wind test's take counts no hours after it.
    let own = guided::FullWind {
        wind_h: None,
        ..half
    };
    std::fs::write(take.join(guided::RESULTS_FILE), own.to_json()).unwrap();
    std::fs::write(take.join(MANIFEST), toml("wind_h = 0.0\n")).unwrap();
    app.load_saved_test(&take);
    assert_eq!(wind(&app), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Wind menu opens on the wind on show, not on hours typed and
/// refused the last time it was open (#1990).
#[test]
fn the_wind_menu_forgets_hours_refused() {
    let (mut app, base) = with_watch("menu-forgets", "Yacht-Master");
    app.pick_wind(WindPick::HoursAgo(2.0));
    app.bench.take.wind.ago = Some("-1".into());
    let _ = window_out(&mut app, 1280.0);
    assert_eq!(app.bench.take.wind.ago, None);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            assert!(app.wind_menu(ui).is_none());
        });
    });
    assert_eq!(app.bench.take.wind.ago.as_deref(), Some("2"));
    let _ = std::fs::remove_dir_all(&base);
}

/// A Positions Test's heading names its hours after full wind only where
/// it was given one: never full wind for a wind not given (Miles).
#[test]
fn a_tests_heading_never_calls_an_unset_wind_full_wind() {
    assert_eq!(guided::test_title(None), "This Test");
    assert_eq!(
        guided::test_title(Some(24.24)),
        "This Test, 24.2 h After Full Wind"
    );
}

/// Draw the Position card, `w` wide and as tall as the row, three times.
fn position_card_out(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    w: f32,
    compact: bool,
) -> (egui::FullOutput, egui::Rect) {
    let mut out = None;
    let mut card = egui::Rect::NOTHING;
    for _ in 0..3 {
        let high = theme::READINGS_CARD_H;
        card = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), Vec2::new(w, high));
        out = Some(ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let inner = card.shrink(f32::from(theme::CARD_PADDING));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                app.position_card(&mut child, compact);
            });
        }));
    }
    (out.unwrap(), card)
}

/// The Position card shows the position alone, as on 24 Oct, at every
/// width, at 6 and at 10: the wind is the Listen card's (#1915). The
/// picture is centred on the name, above the picker (#3286).
#[test]
fn the_position_card_shows_no_wind() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    for wind in [Some(WindPick::HoursAgo(24.2)), Some(WindPick::NotGiven)] {
        app.pick_wind(wind.unwrap());
        for (w, compact, ten) in [
            (130.0, true, false),
            (130.0, true, true),
            (POSITION_W, false, false),
            (POSITION_W, false, true),
            (330.0, false, false),
            (330.0, false, true),
        ] {
            app.bench.test.ten_positions = ten;
            let (out, card) = position_card_out(&mut app, &ctx, w, compact);
            let words = painted_text(&out);
            assert!(
                !words.contains("wind") && !words.contains("Wind") && !words.contains("given"),
                "{w} {compact} {ten}: {words}"
            );
            if !compact {
                let rows = CardRows::of(card);
                clock_centred(&out, app.shown_position().name(), rows.controls.top());
            }
        }
    }
}

/// The card's clock picture is centred on its name line, not high
/// beside it (Hugh, #1745).
fn clock_centred(out: &egui::FullOutput, name: &str, buttons: f32) {
    let name = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .expect("the position's name");
    // The picture: what is drawn left of the name, beside its line.
    let pic = out
        .shapes
        .iter()
        .filter(|c| !matches!(c.shape, egui::Shape::Text(_)))
        .map(|c| c.shape.visual_bounding_rect())
        .filter(|r| r.is_positive() && r.right() < name.left() && r.top() > name.top() - 30.0)
        .filter(|r| r.bottom() < buttons)
        .fold(egui::Rect::NOTHING, |a, r| a.union(r));
    assert!(pic.is_positive(), "no picture left of {name:?}");
    assert!(
        (pic.center().y - name.center().y).abs() <= 1.5,
        "picture {pic:?} not centred on {name:?}"
    );
}

/// Draw the Listen card's rows, `w` wide, in a card as tall as the row.
fn listen_card_out(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    w: f32,
    compact: bool,
) -> (egui::FullOutput, egui::Rect) {
    let card =
        egui::Rect::from_min_size(egui::pos2(20.0, 20.0), Vec2::new(w, theme::READINGS_CARD_H));
    let rows = CardRows::of(card);
    let mut out = None;
    // Twice, as egui sizes a box from its last frame.
    for _ in 0..2 {
        out = Some(ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let area = rows.figure.union(rows.controls);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
                app.listen_buttons(&mut child, compact);
            });
        }));
    }
    (out.unwrap(), card)
}

/// Where `text` is drawn in `out`.
fn drawn(out: &egui::FullOutput, text: &str) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == text => {
            Some(t.galley.rect.translate(t.pos.to_vec2()))
        }
        _ => None,
    })
}

/// The Listen card's Average Over and Wind share its foot row, the card
/// no taller (Hugh on #1915), in the widest form that fits whole: never
/// cut or set smaller, stepping down as the card narrows, before a take
/// and from its start alike.
#[test]
fn the_listen_card_shows_the_wind_beside_average_over() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_wind(WindPick::HoursAgo(24.2));
    let live = || {
        timegrapher_core::live::LiveAnalyzer::new(
            48_000,
            timegrapher_core::live::LiveConfig::default(),
        )
    };
    let mut forms = Vec::new();
    for begun in [false, true] {
        app.bench.recording.live = begun.then(live);
        let words = app.wind_field().words;
        for (w, compact) in [
            (500.0, false),
            (330.0, false),
            (LISTEN_W, false),
            (150.0, true),
        ] {
            let (out, card) = listen_card_out(&mut app, &ctx, w, compact);
            let all = painted_text(&out);
            let inner = card.shrink(f32::from(theme::CARD_PADDING));
            let avg_now = fields::duration(app.bench.take.average_s);
            let form = listen_card::FIELD_FORMS
                .iter()
                .copied()
                .find(|f| {
                    drawn(&out, &f.wind(&words)).is_some()
                        && drawn(&out, &f.average(&avg_now)).is_some()
                })
                .unwrap_or_else(|| panic!("{w} {begun}: no Wind box in {all}"));
            let avg = drawn(
                &out,
                &form.average(&fields::duration(app.bench.take.average_s)),
            )
            .unwrap_or_else(|| panic!("{w}: no Average Over box in {all}"));
            let wind = drawn(&out, &form.wind(&words)).unwrap();
            for r in [avg, wind] {
                assert!(
                    inner.contains_rect(r),
                    "{w} {begun}: {r:?} cut by {inner:?}"
                );
            }
            assert!(
                (avg.center().y - wind.center().y).abs() < 1.0,
                "{w}: one row"
            );
            assert!(wind.left() > avg.right(), "{w}: Wind after Average Over");
            if form.labels {
                assert!(drawn(&out, "Average Over").is_some(), "{w}: {all}");
            }
            forms.push((w, begun, form));
        }
    }
    // The widest card says it all beside its labels; the forms step down.
    for begun in [false, true] {
        let mine: Vec<listen_card::FieldForm> =
            forms.iter().filter(|f| f.1 == begun).map(|f| f.2).collect();
        assert_eq!(mine[0], listen_card::FIELD_FORMS[0], "{begun}");
        let at = |f: &listen_card::FieldForm| {
            listen_card::FIELD_FORMS
                .iter()
                .position(|g| g == f)
                .unwrap()
        };
        assert!(mine.windows(2).all(|p| at(&p[0]) <= at(&p[1])), "{mine:?}");
    }
}

/// The frame of the box whose words are drawn at `words` in `out`: the
/// smallest rect painted round them.
fn box_frame(out: &egui::FullOutput, words: egui::Rect) -> Option<egui::Rect> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect.contains_rect(words) => Some(r.rect),
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
}

/// In windows 800 to 1000 wide, at every average, before a take and from
/// its start, Average Over's and the Wind box's frames keep inside the
/// Listen card's padding: at 800 wide the Wind box ran 12 pt into the
/// right padding (Walter on #2565).
#[test]
fn the_listen_cards_boxes_keep_inside_its_padding() {
    // egui snaps the boxes' edges to its pixels: a box measured to fit
    // can end a few hundredths of a point past.
    const SNAP: f32 = 0.1;
    let pad = f32::from(theme::CARD_PADDING);
    let theme_pad = super::super::tests::themed()
        .style()
        .spacing
        .button_padding
        .x;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_wind(WindPick::HoursAgo(24.2));
    for begun in [false, true] {
        app.bench.recording.live = begun.then(|| {
            timegrapher_core::live::LiveAnalyzer::new(
                48_000,
                timegrapher_core::live::LiveConfig::default(),
            )
        });
        for w in [800.0, 900.0, 1000.0] {
            for a in AVERAGES {
                app.set_average(a);
                let (out, form) = window_out(&mut app, w);
                let avg_now = fields::duration(a);
                let words = app.wind_field().words;
                let frame = |t: &str| {
                    let at = drawn(&out, t).unwrap();
                    box_frame(&out, at).unwrap_or_else(|| panic!("{w} {a}: no frame round {t}"))
                };
                let avg = frame(&form.average(&avg_now));
                let wind = frame(&form.wind(&words));
                let card = box_frame(&out, avg.union(wind).expand(1.0)).unwrap();
                let inner = card.shrink(pad);
                for r in [avg, wind] {
                    assert!(
                        r.left() >= inner.left() - SNAP && r.right() <= inner.right() + SNAP,
                        "{w} {a} {begun}: {r:?} past {inner:?}"
                    );
                }
                assert!(wind.left() > avg.right(), "{w} {a}: boxes overlap");
                // Where the row fits whole (1000 wide, up to 30 s; "1 min"
                // needs a little of it), the boxes keep the theme's
                // padding, as before (Vernon on #2653).
                if w == 1000.0 && a <= 30.0 {
                    let words_w = drawn(&out, &form.average(&avg_now)).unwrap().width();
                    assert!(
                        (avg.width() - words_w - 2.0 * theme_pad).abs() < SNAP,
                        "{a} {begun}: {avg:?} round {words_w} words"
                    );
                }
            }
        }
    }
}

/// The window at `w` x 1080 after three frames, and a form whose words
/// its Listen card's foot row says (the last two say the same).
fn window_out(app: &mut TimegrapherApp, w: f32) -> (egui::FullOutput, listen_card::FieldForm) {
    let ctx = super::super::tests::themed();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, 1080.0));
    let mut out = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    let words = app.wind_field().words;
    let avg_now = fields::duration(app.bench.take.average_s);
    let form = listen_card::FIELD_FORMS
        .iter()
        .copied()
        .find(|f| {
            drawn(&out, &f.wind(&words)).is_some() && drawn(&out, &f.average(&avg_now)).is_some()
        })
        .unwrap_or_else(|| panic!("{w}: no boxes in {}", painted_text(&out)));
    (out, form)
}

/// The window at `w` x `h`: the Wind box's form as drawn, and where.
fn window_wind(app: &mut TimegrapherApp, w: f32, h: f32) -> (listen_card::FieldForm, egui::Rect) {
    let ctx = super::super::tests::themed();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h));
    let mut out = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    let words = app.wind_field().words;
    let avg_now = fields::duration(app.bench.take.average_s);
    listen_card::FIELD_FORMS
        .iter()
        .find_map(|f| {
            let wind = drawn(&out, &f.wind(&words))?;
            let avg = drawn(&out, &f.average(&avg_now))?;
            assert!((wind.center().y - avg.center().y).abs() < 1.0, "one row");
            Some((*f, wind))
        })
        .unwrap_or_else(|| panic!("{w}: no Wind box: {}", painted_text(&out)))
}

/// The cards' row keeps its height in every window (Hugh on #1915); the
/// Listen card widens for the Wind box in words where the reading cards
/// keep their full width: its second form at 1920 x 1080, its third at
/// 1600 x 900; at 1280 x 800
/// and 800 x 560, where they can't, it keeps today's width.
#[test]
fn the_listen_card_widens_for_the_wind_where_there_is_room() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_wind(WindPick::HoursAgo(24.2));
    let forms = &listen_card::FIELD_FORMS;
    assert_eq!(window_wind(&mut app, 1920.0, 1080.0).0, forms[1]);
    assert_eq!(window_wind(&mut app, 1600.0, 900.0).0, forms[2]);
    // From a take's start, the second form still fits at 1920 (Walter and
    // Hugh on #1926): "Wind: 54.1 h at start".
    app.pick_wind(WindPick::HoursAgo(54.1));
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::new(
        48_000,
        timegrapher_core::live::LiveConfig::default(),
    ));
    assert_eq!(window_wind(&mut app, 1920.0, 1080.0).0, forms[1]);
    app.bench.recording.live = None;
    for (w, h) in [(1280.0, 800.0), (800.0, 560.0)] {
        let (form, _) = window_wind(&mut app, w, h);
        assert!(
            !form.labels && form.wind == listen_card::WindForm::Name,
            "{w}: {form:?}"
        );
    }
}

/// A wider Listen card never takes a reading card under its full width
/// (Hugh on #1915).
#[test]
fn a_wider_listen_card_leaves_the_readings_whole() {
    let mut seen = [false; 2];
    for total in (600..2600).step_by(10) {
        let w = readouts::six_widths(total as f32, theme::GAP);
        if w[1] > LISTEN_W {
            assert!(w[2] >= READING_FULL_W, "{total}: {w:?}");
            seen[usize::from(w[1] == readouts::LISTEN_WIDE_W)] = true;
        }
    }
    assert_eq!(seen, [true; 2], "both wider forms are used");
}

/// Hovering a box in `out` at `text`: what the window then says.
fn hovered_at(app: &mut TimegrapherApp, ctx: &egui::Context, text: &str, w: f32) -> String {
    let (out, _) = listen_card_out(app, ctx, w, true);
    let at = drawn(&out, text).unwrap_or_else(|| panic!("{text}: {}", painted_text(&out)));
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let card = egui::Rect::from_min_size(
                    egui::pos2(20.0, 20.0),
                    Vec2::new(w, theme::READINGS_CARD_H),
                );
                let rows = CardRows::of(card);
                let area = rows.figure.union(rows.controls);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
                app.listen_buttons(&mut child, true);
            });
        })
    };
    pass(app, vec![egui::Event::PointerMoved(at.center())]);
    pass(app, Vec::new());
    painted_text(&pass(app, Vec::new()))
}

/// The compact card's boxes have no arrows, so their hovers say a click
/// opens them (Hugh on #1915).
#[test]
fn the_compact_cards_boxes_say_a_click_opens_them() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_wind(WindPick::HoursAgo(2.0));
    let w = readouts::six_widths(600.0, theme::GAP)[1];
    let wind = hovered_at(&mut app, &ctx, "Wind", w);
    assert!(wind.contains("Click to set the wind."), "{wind}");
    let avg = hovered_at(&mut app, &ctx, "10 s", w);
    assert!(
        avg.contains("Average Over: 10 s. Click to change."),
        "{avg}"
    );
}

/// Once a take has begun, the Wind field shows the hours from full wind
/// to its start, and can still be set, counting from its start (#1935):
/// Full Wind at Start, some hours before it began, or Not Given.
#[test]
fn the_wind_is_set_from_a_takes_start_once_it_has_begun() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_wind(WindPick::HoursAgo(2.0));
    let before = app.wind_field();
    assert_eq!(before.words.value, "Full 2.0 h ago");
    assert!(before.settable && before.given);
    assert!(
        before.hover.starts_with("Full wind 2.0 h ago. "),
        "{}",
        before.hover
    );
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::new(
        48_000,
        timegrapher_core::live::LiveConfig::default(),
    ));
    let during = app.wind_field();
    assert_eq!(during.words.value, "Began 2.0 h after full");
    assert!(
        during.settable,
        "a Quick Listen begun can still be given its wind"
    );
    assert!(
        during.hover
            == "Full wind 2.0 h before it began, saved with the take. Click to change it, \
                counted from Start.",
        "{}",
        during.hover
    );
    app.pick_wind(WindPick::AtStart);
    assert_eq!(app.wind_field().words.value, "Began 0.0 h after full");
    app.pick_wind(WindPick::HoursBefore(3.04));
    assert_eq!(app.wind_field().words.value, "Began 3.0 h after full");
    app.pick_wind(WindPick::NotGiven);
    let none = app.wind_field();
    assert_eq!(none.words.value, "Not given");
    assert!(!none.given, "muted");
    assert_eq!(
        none.hover,
        "Wind not given. Click to set it, counted from Start."
    );
    // A Complication Test doesn't set the wind: still settable (Gus).
    app.bench.test.guided = Some(guided::Test::complication(Position::DialUp));
    assert!(app.wind_field().settable);
    app.bench.test.guided = None;
    // A test that sets its own wind keeps the field fixed.
    app.bench.test.reserve = Some(reserve::Test::new(
        Position::CrownLeft,
        true,
        String::new(),
        0.0,
    ));
    let fixed = app.wind_field();
    assert!(!fixed.settable);
    assert_eq!(
        fixed.hover,
        "Wind not given. Set by the test, and saved with its take."
    );
}

/// Start on the Positions Test's full-wind step, on a take already
/// listening, sets full wind now and leaves that take no wind: never
/// moved back to the take's start to fill one in (Norm on #1947).
#[test]
fn a_full_wind_test_started_on_a_take_listening_leaves_it_no_wind() {
    let (mut app, base) = save_failure_fixture("wind-run-on");
    let _tx = queued_capture(&mut app, &base);
    app.resume_microphone();
    assert!(app.running(), "{:?}", app.message);
    let began = app.began_unix().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    app.start_guided(None);
    assert!(app.bench.test.guided.is_some(), "{:?}", app.message);
    assert!(
        app.wound_unix().unwrap() > began,
        "full wind now, not moved back"
    );
    assert_eq!(app.take_wind_h(), None);
    assert!(app
        .take_manifest()
        .recordings
        .iter()
        .all(|r| r.wind_h.is_none()));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// A take begun and saved already, its wind set late, has it in its
/// session file at once, as its next save writes it; and a full wind
/// after the take began gives it none, never 0 h (Norm on #1935).
#[test]
fn a_wind_set_late_is_saved_with_the_take() {
    let (mut app, base) = save_failure_fixture("wind-late");
    app.pick_wind(WindPick::NotGiven);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    let wind_saved = || {
        let (m, _) = read_manifest(&saved).unwrap().unwrap();
        timegrapher_core::full_wind::take_wind_h(&m)
    };
    assert_eq!(wind_saved(), None);
    app.pick_wind(WindPick::HoursBefore(5.0));
    assert_eq!(app.take_wind_h(), Some(5.0));
    assert_eq!(wind_saved(), Some(5.0), "in its session file at once");
    assert!(app
        .take_manifest()
        .recordings
        .iter()
        .all(|r| r.wind_h == Some(5.0)));
    // A full wind after the start: no wind for the take, not a filled 0 h.
    let after = app.began_unix().unwrap() + 60.0;
    app.set_wound(Some(after));
    assert_eq!(app.take_wind_h(), None);
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// A Power Reserve Test that finds the watch stopped lets its wind go:
/// the field says Not given, and so do the takes after, while the test's
/// own take keeps its full wind at its start (Shane, #2001).
#[test]
fn a_power_reserve_test_that_runs_down_lets_the_wind_go() {
    let (mut app, base) = save_failure_fixture("wind-run-down");
    app.pick_wind(WindPick::HoursAgo(30.0));
    app.begin_reserve();
    app.bench.test.reserve.as_mut().unwrap().ending = Some(power_reserve::Ending::Stopped);
    app.end_reserve();
    assert_eq!(app.wound_unix(), None);
    assert!(app
        .take_manifest()
        .recordings
        .iter()
        .all(|r| r.wind_h == Some(0.0)));
    // Thrown away, the stop still stands.
    app.new_session();
    assert_eq!(app.wind_field().words.value, "Not given");
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// A test whose take is thrown away leaves no facts behind: the wind its
/// Start set goes back to what it was before (Shane, #2001). The same from
/// Throw Away on the Keep question and from a new session discarding a
/// test still running; a test whose take was saved keeps its Start's wind.
#[test]
fn a_test_thrown_away_puts_the_wind_back() {
    let field_after = |how: &str| {
        let (mut app, base) = save_failure_fixture(&format!("wind-discard-{how}"));
        app.pick_wind(WindPick::HoursAgo(5.0));
        app.begin_reserve();
        assert_eq!(app.wind_field().words.value, "Began 0.0 h after full");
        match how {
            // Left running, its sound discarded for a new session.
            "new" => app.new_session(),
            // Ended by hand, then Throw Away on the Keep question.
            "keep-question" => {
                app.bench.test.reserve.as_mut().unwrap().ending =
                    Some(power_reserve::Ending::ByHand);
                app.end_reserve();
                app.bench.test.test_keep = None;
                app.new_session();
            }
            // Saved, then a new session: the take keeps its wind.
            _ => {
                app.save_into(&base.join("saved"));
                app.wait_for_save();
                assert!(app.bench.session.saved_to().is_some(), "{:?}", app.message);
                app.new_session();
            }
        }
        let words = app.wind_field().words.value;
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(base);
        words
    };
    assert_eq!(field_after("keep-question"), "Full 5.0 h ago");
    assert_eq!(field_after("new"), "Full 5.0 h ago");
    assert_eq!(field_after("saved"), "Full 0.0 h ago");
}

/// Shane's sequence on #2001: no wind ever given, a Positions Test begun
/// and thrown away; the next take says Not given, not "Full 0.0 h ago".
/// A wind given by hand during a test stands when it is thrown away
/// (Vernon on #2031), and nothing goes back twice.
#[test]
fn a_thrown_away_test_leaves_no_wind_for_the_next_take() {
    let (mut app, base) = save_failure_fixture("wind-discard-positions");
    let _tx = queued_capture(&mut app, &base);
    app.pick_wind(WindPick::NotGiven);
    app.start_guided(None);
    assert!(app.bench.test.guided.is_some(), "{:?}", app.message);
    assert!(app.wound_unix().is_some(), "Start set full wind");
    app.new_session();
    assert_eq!(app.wind_field().words.value, "Not given");
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);

    let (mut app, base) = save_failure_fixture("wind-discard-by-hand");
    app.pick_wind(WindPick::HoursAgo(5.0));
    app.begin_reserve();
    app.pick_wind(WindPick::HoursBefore(3.0));
    app.new_session();
    assert_eq!(app.wind_field().words.value, "Full 3.0 h ago");
    // A second session thrown away puts nothing back.
    app.pick_wind(WindPick::HoursAgo(2.0));
    app.new_session();
    assert_eq!(app.wind_field().words.value, "Full 2.0 h ago");
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// With a watch picked, the wind put back is the watch's own, kept in
/// Watches.
#[test]
fn a_thrown_away_test_puts_the_watchs_wind_back() {
    let (mut app, base) = with_watch("discard", "Explorer");
    app.pick_wind(WindPick::HoursAgo(5.0));
    let before = app.open_watch().unwrap().watch.full_wind.clone();
    app.begin_reserve();
    assert_ne!(app.open_watch().unwrap().watch.full_wind, before);
    app.new_session();
    assert_eq!(app.wind_field().words.value, "Full 5.0 h ago");
    let root = base.join("Timegrapher Data");
    let again = library::Library::read(&root).unwrap();
    assert_eq!(again.find("Explorer").unwrap().watch.full_wind, before);
    let _ = std::fs::remove_dir_all(&base);
}

/// The wind goes back only to the watch whose test's Start set it: a test
/// stopped on watch A, then watch B picked and the take thrown away, never
/// writes A's earlier wind into B (Trevor on #2136).
#[test]
fn a_thrown_away_test_never_puts_the_wind_into_another_watch() {
    let (mut app, base) = with_watch("discard-other", "Explorer");
    if let Ok(Some(lib)) = &mut app.library {
        lib.add(&library::Watch::new("Pepsi")).unwrap();
    }
    let pepsi = match &app.library {
        Ok(Some(lib)) => lib.find("Pepsi").unwrap().watch.id.clone(),
        _ => panic!("no library"),
    };
    app.pick_wind(WindPick::HoursAgo(5.0));
    app.begin_reserve();
    let started = app.open_watch().unwrap().watch.full_wind.clone();
    app.pick_watch(&pepsi);
    assert_eq!(app.open_watch().unwrap().watch.id, pepsi);
    app.new_session();
    let root = base.join("Timegrapher Data");
    let again = library::Library::read(&root).unwrap();
    assert_eq!(again.find("Pepsi").unwrap().watch.full_wind, None);
    assert_eq!(again.find("Explorer").unwrap().watch.full_wind, started);
    let _ = std::fs::remove_dir_all(&base);
}

/// The wind goes back only when the take its test's Start was pressed on
/// is the one thrown away: another take begun since, then thrown away,
/// leaves the Start's wind (Trevor on #2136).
#[test]
fn a_thrown_away_take_puts_back_only_its_own_tests_wind() {
    let (mut app, base) = save_failure_fixture("wind-discard-other-take");
    app.pick_wind(WindPick::HoursAgo(5.0));
    app.begin_reserve();
    if let Some(r) = app.bench.session.recorder.take() {
        let _ = r.finish(None);
    }
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("other"), app.info("test", 48000, 16)).unwrap());
    app.new_session();
    assert_eq!(app.wind_field().words.value, "Full 0.0 h ago");
    let _ = std::fs::remove_dir_all(base);
}

/// Full-wind results kept over `positions` (their codes).
fn full_over(positions: &[Position]) -> guided::FullWind {
    guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        format: guided::RESULTS_FORMAT.to_string(),
        began_utc: "2026-10-25T09:00:00.000Z".into(),
        began_unix: 1_792_918_800.0,
        watch: "Daytona".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: positions
            .iter()
            .map(|p| guided::KeptRow {
                position: p.code().into(),
                rate_s_per_day: Some(4.0),
                amplitude_deg: None,
                beat_error_ms: None,
                beat_error_source: None,
                ses: timegrapher_core::session::FigureSes::NONE,
                stand_notes: Vec::new(),
                masked: Vec::new(),
                correction: None,
                clock_corrected: None,
            })
            .collect(),
        stops: Vec::new(),
        sphere: None,
    }
}

/// All ten, as the Positions Test's picker keeps them.
fn ten() -> RunDownPositions {
    use timegrapher_core::plan::picks;
    picks::kept(&picks::ORDER)
}

/// The next Positions Test against full-wind results is their 24 hour
/// half: the picker shows, and the test runs, their positions, not its
/// own, and a half of a Ten test puts the card at 10 (Hugh 159 on
/// #3091).
#[test]
fn a_24_hour_half_runs_its_full_wind_tests_list_not_the_menus() {
    // No watch, a Six test's results loaded, the menu left on Ten.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.test.test_positions = ten();
    app.bench.test.guided_earlier = Some(full_over(&guided::ORDER));
    app.bench.test.guided_earlier_file = true;
    assert_eq!(app.next_list(), (guided::List::Six, true));
    app.bench.test.guided_earlier = None;
    assert_eq!(app.next_list(), (guided::List::Ten, false));

    // A Ten test's half, the menu on Six: ten stops, the card at 10.
    let (mut app, base) = save_failure_fixture("half-of-ten");
    let _tx = queued_capture(&mut app, &base);
    app.bench.test.test_positions = RunDownPositions::CycleSix;
    app.bench.test.ten_positions = false;
    app.start_guided(Some(full_over(&guided::TEN_ORDER)));
    let test = app.bench.test.guided.as_ref().expect("the test runs");
    assert_eq!(test.order(), guided::TEN_ORDER);
    assert!(app.bench.test.ten_positions);
    // While it runs, the menu shows its list (Walter 195).
    assert_eq!(app.next_list(), (guided::List::Ten, true));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// The next test begins in the first of the positions picked, and a test
/// running shows its own, whatever the picker holds by then (Walter 195).
#[test]
fn the_picker_shows_the_positions_of_the_test_running() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.next_first_stop(), "Dial Up");
    let two = [Position::DialDown, Position::Up10h30];
    app.bench.test.test_positions = timegrapher_core::plan::picks::kept(&two.map(|p| p.core()));
    assert_eq!(app.next_first_stop(), "Dial Down");
    assert_eq!(app.next_positions(), (two.to_vec(), false));
    app.bench.test.guided = Some(guided::Test::of_positions(&app.test_positions()));
    app.bench.test.test_positions = RunDownPositions::CycleSix;
    assert_eq!(app.next_positions(), (two.to_vec(), false));
    assert_eq!(app.next_list(), (guided::List::Picked, false));
}

/// The 24 hour half of a test made with typed angles, before #3705, can't
/// be started: Start Test and New Test are greyed saying why. The same
/// results with named positions alone start.
#[test]
fn the_half_of_a_typed_angles_test_is_greyed_saying_why() {
    use timegrapher_core::stop::Stop;
    let mut full = full_over(&[Position::DialUp]);
    full.stops = vec![
        Position::DialUp.core().into(),
        Stop::typed("Wrist Out", 30.0, 90.0).unwrap(),
    ];
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.new_take(NewTake::Positions, false);
    app.bench.test.guided_earlier = Some(full.clone());
    assert!(app.next_has_typed());
    assert_eq!(
        app.start_test_why_not().as_deref(),
        Some("This test has typed angles, which are no longer measured")
    );
    full.stops.pop();
    app.bench.test.guided_earlier = Some(full);
    assert!(!app.next_has_typed());
    assert_eq!(app.start_test_why_not(), None);
}

/// With a watch, a full-wind Ten pick is the next test's list only in 24
/// Hours After: back in Full Wind, with the pick still shown, the 6 | 10
/// switch is live and shows the list the next test and a plan's Full
/// Wind step run (Walter 195 on #3091).
#[test]
fn back_in_full_wind_the_switch_shows_the_list_the_next_test_runs() {
    let (mut app, base) = with_watch("list-follows-wind", "Seiko 5");
    assert!(app.open_watch().is_some());
    app.bench.test.test_positions = RunDownPositions::CycleSix;
    app.bench.test.guided_after = true;
    app.bench.test.guided_earlier = Some(full_over(&guided::TEN_ORDER));
    assert_eq!(app.next_list(), (guided::List::Ten, true));
    app.bench.test.guided_after = false;
    assert_eq!(app.next_list(), (guided::List::Six, false));
    let _ = std::fs::remove_dir_all(base);
}

/// A whole-sphere test's positions have longer names than the picker has
/// room for: the name is cut there, and the › and all else stay inside the
/// card, its padding kept (#3064).
#[test]
fn a_leaning_positions_name_stays_inside_the_position_card() {
    use timegrapher_core::sphere::SphereSize;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    for stop in SphereSize::P50.stops() {
        let p = Position::of_core(stop.key().unwrap()).unwrap();
        app.bench.take.position = p;
        let name = p.name_in(app.position_names);
        for (w, compact) in [(POSITION_W, false), (POSITION_COMPACT_W, true)] {
            let (out, card) = position_card_out(&mut app, &ctx, w, compact);
            // The compact box takes a little of the padding for the names.
            let pad = match compact {
                true => 6.0,
                false => f32::from(theme::CARD_PADDING) - 0.5,
            };
            let inner = card.shrink(pad);
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    let at = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(
                        inner.left() <= at.left() && at.right() <= inner.right(),
                        "{name}: {:?} at {at:?}",
                        t.galley.text()
                    );
                }
            }
            assert_eq!(drawn(&out, "›").is_some(), !compact, "{name}");
        }
    }
}

/// On a compact card (112 points at 800 and 1000 wide) every position's
/// name is whole inside the card, box and all, in all four Position Names
/// (#3461), and so is "Not known" after each.
#[test]
fn every_position_fits_the_compact_position_card() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.test.ten_positions = true;
    for names in position::Names::ALL {
        app.position_names = names;
        // Not known, after each: its words, not the last position's.
        for (p, unplaced) in Position::TEN
            .into_iter()
            .flat_map(|p| [(p, false), (p, true)])
        {
            app.bench.take.position = p;
            app.bench.session.set_unplaced(unplaced);
            let (out, card) = position_card_out(&mut app, &ctx, POSITION_COMPACT_W, true);
            let name = match unplaced {
                true => "Not known",
                false => p.name_in(names),
            };
            let words = (out.shapes.iter())
                .find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == name && !t.galley.elided => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name} is drawn whole"));
            // The box behind the name, the smallest rect drawn round it.
            let field = (out.shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r) if r.rect.contains_rect(words) => Some(r.rect),
                    _ => None,
                })
                .min_by(|a, b| a.area().total_cmp(&b.area()))
                .expect("its box");
            let (left, right) = (field.left() - card.left(), card.right() - field.right());
            assert!(left >= 6.0 && right >= 6.0, "{name}: {left} {right}");
            assert!((left - right).abs() < 1.0, "{name}: {left} {right}");
            assert!(words.left() - field.left() >= 3.5, "{name} has room");
            let off = words.center().x - field.center().x;
            assert!(off.abs() < 1.0, "{name} is centred: {off}");
        }
    }
}

/// A recording added to a watch whose session file spells its lift angle
/// `lift_angle` keeps that one spelling when the lift is filled in, and
/// opens afterwards (#3935).
#[test]
fn a_lift_filled_in_keeps_the_spelling_it_has() {
    let take = std::env::temp_dir().join(format!("otg-fill-lift-{}", std::process::id()));
    std::fs::create_dir_all(&take).unwrap();
    let fill = Fill {
        bph: None,
        lift: Some((52.0, true)),
        position: None,
        started_utc: None,
        duration_s: 0.0,
    };
    for key in ["lift", "lift_angle"] {
        let toml = format!("{key} = 55.0\nlift_known = false\n\n[[recording]]\nfile = \".\"\n");
        std::fs::write(take.join(MANIFEST), toml).unwrap();
        fill_take(&take, &library::Watch::new("Pepsi"), &fill).unwrap();
        let (m, _) = read_manifest(&take).expect(key).unwrap();
        assert_eq!((m.lift, m.lift_known), (Some(52.0), Some(true)), "{key}");
    }
    let _ = std::fs::remove_dir_all(&take);
}

/// #4024: Edit Watch, open while a test finds the watch stopped, saves
/// what was typed and leaves the full wind as the test left it.
#[test]
fn the_edit_watch_form_leaves_a_wind_let_go_meanwhile() {
    let (mut app, base) = with_watch("4024", "Pepsi");
    app.set_wound(Some(1_700_000_000.0));
    let watch = app.open_watch().unwrap().watch.clone();
    assert!(watch.full_wind.is_some());
    app.watches_view.watch_form = Some(crate::watches::Form {
        watch: library::Watch {
            lift: Some(51.5),
            ..watch
        },
        new: false,
        error: None,
    });
    app.wind_let_down();
    // Its balance kept meanwhile, as Dynamic Poise keeps one, and its
    // notes and a field, typed on its page.
    let mut now = app.open_watch().unwrap().watch.clone();
    now.notes = Some("Serviced".into());
    now.fill_field("Customer", "", "Ada").unwrap();
    let balance = toml::Table::from_iter([("screws".to_string(), toml::Value::Integer(8))]);
    now.balance_kept = Some(balance.clone());
    let Ok(Some(lib)) = &mut app.library else {
        panic!("no library")
    };
    lib.update(&now).unwrap();
    app.save_watch_form();
    let watch = &app.open_watch().unwrap().watch;
    assert_eq!(watch.lift, Some(51.5));
    assert_eq!(watch.notes.as_deref(), Some("Serviced"));
    assert_eq!(watch.fields.len(), 1);
    assert_eq!(watch.full_wind, None);
    assert_eq!(watch.balance_kept, Some(balance));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// [`with_watch`] with a take begun on it, and a second station's bench on
/// the same watch.
fn two_on_one_watch(tag: &str) -> (TimegrapherApp, PathBuf) {
    let (mut app, base) = with_watch(tag, "Pepsi");
    app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
    begin_take(&mut app, &base.join("live"));
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    let id = app.open_watch().unwrap().watch.id.clone();
    app.with_bench(1, |a| a.pick_watch(&id)).unwrap();
    (app, base)
}

/// A take of a second begun on the bench shown, its recording in `dir`.
fn begin_take(app: &mut TimegrapherApp, dir: &Path) {
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(dir, info).unwrap());
    append_save_test_second(app, 1);
}

/// Every entry's hours since full wind, as the take would be saved now.
fn winds(app: &TimegrapherApp) -> Vec<Option<f64>> {
    let m = app.take_manifest();
    assert!(!m.recordings.is_empty());
    m.recordings.iter().map(|r| r.wind_h).collect()
}

/// A take keeps the wind it began with, whatever another station, Edit
/// Watch or the command line sets for its watch since: on its card and in
/// each save (Walter 303 on #4187). The next take starts from the watch's.
#[test]
fn a_take_keeps_its_wind_when_its_watch_is_wound_elsewhere() {
    type Set = fn(&mut TimegrapherApp);
    let ways: [(&str, Set); 4] = [
        ("start-test", |a| a.started_from_full_wind(true)),
        ("full-wind-now", |a| a.pick_wind(WindPick::Now)),
        ("hours-ago", |a| a.pick_wind(WindPick::HoursAgo(9.0))),
        ("not-given", |a| a.pick_wind(WindPick::NotGiven)),
    ];
    for (way, set) in ways {
        let (mut app, base) = two_on_one_watch(&format!("4187-{way}"));
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
        let before = app.wound_unix();
        app.with_bench(1, set).unwrap();
        assert_ne!(app.wound_unix(), before, "{way}: the watch's");
        let words = app.wind_field().words.value;
        assert_eq!(words, "Began 5.0 h after full", "{way}");
        assert_eq!(app.take_wind_h(), Some(5.0), "{way}");
        assert!(winds(&app).iter().all(|h| *h == Some(5.0)), "{way}");
        // Saved again, as with a lift angle set since.
        append_save_test_second(&mut app, 2);
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let (m, _) = read_manifest(&saved).unwrap().unwrap();
        assert_eq!(full_wind::take_wind_h(&m), Some(5.0), "{way}");
        // The next take is the watch's.
        let watchs = app.wound_unix();
        begin_take(&mut app, &base.join("next"));
        assert_eq!(app.take_wound(), watchs, "{way}: the next take");
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The take's own Wind field still changes it, and the watch's with it,
/// but never a wind the watch was given elsewhere since (#4187). A watch found
/// stopped is let down, its take's wind kept.
#[test]
fn a_takes_wind_field_leaves_a_later_wind_of_the_watch() {
    let (mut app, base) = two_on_one_watch("4187-field");
    app.pick_wind(WindPick::HoursBefore(3.0));
    assert_eq!(app.take_wind_h(), Some(3.0));
    assert_eq!(app.wound_unix(), app.take_wound(), "the watch's too");
    app.with_bench(1, |a| a.pick_wind(WindPick::Now)).unwrap();
    let later = app.wound_unix();
    app.pick_wind(WindPick::HoursBefore(7.0));
    assert_eq!(app.take_wind_h(), Some(7.0));
    assert_eq!(app.wound_unix(), later, "the later one stays");
    // Found stopped, the watch is let down; the take keeps its wind.
    app.wind_let_down();
    assert_eq!((app.wound_unix(), app.take_wind_h()), (None, Some(7.0)));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen with no wind of its own takes that of the watch it is
/// given, heard still, stopped, or by a pick before its save, and keeps it
/// from then on; one set by hand stays, and so does a watch's own take's
/// (Walter 303 on #4193).
#[test]
fn a_quick_listen_given_a_watch_takes_its_wind_if_it_has_none() {
    type Give = fn(&mut TimegrapherApp, &str);
    let ways: [(&str, Give); 3] = [
        ("heard", |a, id| {
            a.keep_in_watch(id);
            assert!(a.running(), "{:?}", a.message);
            a.save_again();
        }),
        ("stopped", |a, id| {
            a.stop_listening();
            a.keep_in_watch(id);
        }),
        ("picked", |a, id| {
            a.stop_listening();
            a.pick_watch(id);
            a.save_again();
        }),
    ];
    for (way, give) in ways {
        for (by_hand, want) in [(None, 5.0), (Some(2.0), 2.0)] {
            let what = format!("{way}, {by_hand:?}");
            let (mut app, base) = with_watch(&format!("4193-{way}-{}", by_hand.is_some()), "Pepsi");
            app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
            let id = app.open_watch().unwrap().watch.id.clone();
            app.pick_unsorted();
            begin_take(&mut app, &base.join("live"));
            let _tx = queued_capture(&mut app, &base);
            app.bench.recording.quick_listen = true;
            assert_eq!(app.take_wind_h(), None, "{what}");
            if let Some(h) = by_hand {
                app.pick_wind(WindPick::HoursBefore(h));
            }
            give(&mut app, &id);
            app.wait_for_save();
            assert_eq!(app.take_wind_h(), Some(want), "{what}");
            let saved = app.bench.session.saved_to();
            let saved = saved.unwrap_or_else(|| panic!("{what}: {:?}", app.message));
            let (m, _) = read_manifest(saved).unwrap().unwrap();
            assert_eq!(full_wind::take_wind_h(&m), Some(want), "{what}");
            // Its own from then on.
            app.set_watch_wound(Some(guided::unix_now()));
            assert_eq!(app.take_wind_h(), Some(want), "{what}");
            app.bench.session.discard_recording();
            let _ = std::fs::remove_dir_all(&base);
        }
    }
    // The watch's own take, its wind not given, stays so with the watch
    // wound since and picked again.
    let (mut app, base) = with_watch("4193-own", "Pepsi");
    let id = app.open_watch().unwrap().watch.id.clone();
    begin_take(&mut app, &base.join("live"));
    let _tx = queued_capture(&mut app, &base);
    app.set_watch_wound(Some(guided::unix_now() - 5.0 * 3600.0));
    app.stop_listening();
    app.pick_watch(&id);
    assert_eq!(app.take_wind_h(), None);
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen given a watch that was wound after it began has no
/// wind, and one begun on a watch, with no wind, never takes another
/// watch's: picked straight, or by way of Unsorted Takes (Norm 263 on
/// #4193).
#[test]
fn a_take_given_a_watch_never_takes_a_wind_that_isnt_its_own() {
    let (mut app, base) = with_watch("4193-after", "Pepsi");
    let id = app.open_watch().unwrap().watch.id.clone();
    app.pick_unsorted();
    begin_take(&mut app, &base.join("live"));
    let after = app.began_unix().unwrap() + 60.0;
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.quick_listen = true;
    app.stop_listening();
    wind_watch(&mut app, &id, after);
    app.keep_in_watch(&id);
    app.wait_for_save();
    assert_eq!(app.wound_unix().map(f64::round), Some(after.round()));
    assert_eq!(app.take_wind_h(), None);
    assert!(winds(&app).iter().all(Option::is_none));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);

    for by_unsorted in [false, true] {
        let (mut app, base) = with_watch(&format!("4193-other-{by_unsorted}"), "Pepsi");
        let Ok(Some(lib)) = &mut app.library else {
            panic!("no library")
        };
        lib.add(&library::Watch::new("Diver")).unwrap();
        let diver = lib.find("Diver").unwrap().watch.id.clone();
        wind_watch(&mut app, &diver, guided::unix_now() - 5.0 * 3600.0);
        begin_take(&mut app, &base.join("live"));
        if by_unsorted {
            app.pick_unsorted();
        }
        app.pick_watch(&diver);
        assert!(app.wound_unix().is_some(), "Diver's");
        assert_eq!(app.take_wind_h(), None, "{by_unsorted}");
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The watch `id` wound at `at`, Unix seconds, whatever watch is picked.
fn wind_watch(app: &mut TimegrapherApp, id: &str, at: f64) {
    let Ok(Some(lib)) = &mut app.library else {
        panic!("no library")
    };
    let of = lib.watches.iter().find(|e| e.watch.id == id);
    let mut w = of.unwrap().watch.clone();
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(at);
    w.full_wind = Some(timegrapher_core::recorder::utc(at));
    lib.update(&w).unwrap();
}

/// A test thrown away puts the wind back only where its own Start's still
/// stands: the watch wound for another station's test since keeps that
/// (#4187).
#[test]
fn a_thrown_away_test_leaves_a_later_wind_of_the_watch() {
    let (mut app, base) = two_on_one_watch("4187-thrown");
    app.begin_reserve();
    app.with_bench(1, |a| a.pick_wind(WindPick::HoursAgo(1.0)))
        .unwrap();
    let later = app.wound_unix();
    app.new_session();
    assert_eq!(app.wound_unix(), later);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen kept in Unsorted Takes, then filed under a watch, takes
/// its wind too: on its card and in its next save.
#[test]
fn a_quick_listen_filed_under_a_watch_takes_its_wind() {
    let (mut app, base) = with_watch("4193-filed", "Pepsi");
    app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
    let id = app.open_watch().unwrap().watch.id.clone();
    app.pick_unsorted();
    begin_take(&mut app, &base.join("live"));
    app.save_again();
    app.wait_for_save();
    let from = app.bench.session.saved_to().expect("saved").to_path_buf();
    let Ok(Some(lib)) = &mut app.library else {
        panic!("no library")
    };
    let to = lib.move_take(&from, &id).unwrap();
    app.take_moved(&from, &to);
    assert_eq!(app.take_wind_h(), Some(5.0));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// The take gone, the card's Wind is the watch's again: set there, it is
/// the watch's, though another station set it while the take was on show
/// (#4187).
#[test]
fn after_a_take_the_wind_field_sets_the_watchs_again() {
    let (mut app, base) = two_on_one_watch("4187-after");
    app.with_bench(1, |a| a.pick_wind(WindPick::Now)).unwrap();
    app.new_session();
    app.pick_wind(WindPick::HoursAgo(2.0));
    let h = full_wind::hours_since(app.wound_unix().expect("given"), guided::unix_now());
    assert_eq!(h, 2.0);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen's take saved whole, then filed with File Under a Watch,
/// has the watch's wind in its file, its row and on its card, opened again
/// with the watch's settings or not (Walter 303 on #4236).
#[test]
fn a_take_filed_under_a_watch_has_its_wind_in_its_file() {
    for reads_again in [false, true] {
        let (mut app, base) = with_watch(&format!("4236-{reads_again}"), "Pepsi");
        app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
        let mut w = app.open_watch().unwrap().watch.clone();
        w.lift = reads_again.then_some(47.0);
        if let Ok(Some(lib)) = &mut app.library {
            lib.update(&w).unwrap();
        }
        app.pick_unsorted();
        begin_take(&mut app, &base.join("live"));
        let _tx = queued_capture(&mut app, &base);
        app.stop_listening();
        app.save_again();
        app.wait_for_save();
        let from = app.bench.session.saved_to().expect("saved").to_path_buf();
        app.move_take(&from, &w.id);
        let row = app.open_watch().unwrap().takes[0].clone();
        assert_eq!(row.wind_h, Some(5.0), "{reads_again}: {:?}", app.message);
        let began = Instant::now();
        while app.bench.recording.batch.is_some() {
            assert!(began.elapsed().as_secs() < 60, "still opening");
            app.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        let words = app.wind_field().words.value;
        assert_eq!(words, "Began 5.0 h after full", "{reads_again}");
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Quick Listen's take filed under the wrong watch, then moved to the
/// right one, straight or by way of Unsorted Takes, has the right one's
/// wind on its row and its card, and in its next save (Felix 89 on #4321).
#[test]
fn a_take_moved_to_the_right_watch_has_that_ones_wind() {
    for by_unsorted in [false, true] {
        let (mut app, base) = with_watch(&format!("4321-{by_unsorted}"), "Pepsi");
        app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
        let wrong = app.open_watch().unwrap().watch.id.clone();
        let Ok(Some(lib)) = &mut app.library else {
            panic!("no library")
        };
        lib.add(&library::Watch::new("Diver")).unwrap();
        let right = lib.find("Diver").unwrap().watch.id.clone();
        wind_watch(&mut app, &right, guided::unix_now() - 3.0 * 3600.0);
        app.pick_unsorted();
        begin_take(&mut app, &base.join("live"));
        let _tx = queued_capture(&mut app, &base);
        app.stop_listening();
        app.save_again();
        app.wait_for_save();
        let ways: &[(&str, Option<f64>)] = match by_unsorted {
            false => &[(&wrong, Some(5.0)), (&right, Some(3.0))],
            true => &[(&wrong, Some(5.0)), ("", None), (&right, Some(3.0))],
        };
        for (id, want) in ways {
            app.watches_view.take_readings.wait();
            let from = app.bench.session.saved_to().expect("saved").to_path_buf();
            app.move_take(&from, id);
            app.poll();
            assert_eq!(app.take_wind_h(), *want, "{by_unsorted}: {:?}", app.message);
            let now = app.bench.session.saved_to().expect("moved").to_path_buf();
            let (m, _) = read_manifest(&now).unwrap().unwrap();
            assert_eq!(full_wind::take_wind_h(&m), *want, "{by_unsorted}");
            if !id.is_empty() {
                assert_eq!(app.open_watch().unwrap().takes[0].wind_h, *want);
            }
        }
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take begun on a watch, or given its wind by hand, keeps that wind on the
/// Bench and in its file when it moves on (Vernon 412 on #4321).
#[test]
fn a_take_moved_keeps_a_wind_that_isnt_the_watchs() {
    for own_watch in [true, false] {
        let (mut app, base) = with_watch(&format!("4321-own-{own_watch}"), "Pepsi");
        app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
        let first = app.open_watch().unwrap().watch.id.clone();
        let Ok(Some(lib)) = &mut app.library else {
            panic!("no library")
        };
        lib.add(&library::Watch::new("Diver")).unwrap();
        let next = lib.find("Diver").unwrap().watch.id.clone();
        wind_watch(&mut app, &next, guided::unix_now() - 3.0 * 3600.0);
        if own_watch {
            app.pick_with_wind(&first);
        } else {
            app.pick_unsorted();
            app.set_wound(Some(guided::unix_now() - 2.0 * 3600.0));
        }
        let want = Some(if own_watch { 5.0 } else { 2.0 });
        begin_take(&mut app, &base.join("live"));
        let _tx = queued_capture(&mut app, &base);
        app.stop_listening();
        app.save_again();
        app.wait_for_save();
        let ways: &[&str] = if own_watch {
            &[&next]
        } else {
            &[&first, &next]
        };
        for id in ways {
            let from = app.bench.session.saved_to().expect("saved").to_path_buf();
            app.move_take(&from, id);
            // It moves once it is saved and its figures are read.
            let began = Instant::now();
            while app.bench.session.saved_to() == Some(&from) {
                assert!(began.elapsed().as_secs() < 60, "{:?}", app.message);
                app.poll();
                app.move_when_read();
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(app.take_wind_h(), want, "{own_watch}: {:?}", app.message);
            let now = app.bench.session.saved_to().expect("moved").to_path_buf();
            let (m, _) = read_manifest(&now).unwrap().unwrap();
            assert_eq!(full_wind::take_wind_h(&m), want, "{own_watch}");
        }
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A wind given by hand on the Bench stays with the take when it moves on,
/// though it is just the watch's own: set before the take, or once it was
/// given the watch and saved with that one's (#4509). One set to Not Given
/// there takes the next watch's, on the Bench as in its file.
#[test]
fn a_take_moved_keeps_a_wind_set_by_hand_that_is_the_watchs_too() {
    for way in ["before", "given first", "not given"] {
        let (mut app, base) = with_watch(&format!("4509-{way}"), "Pepsi");
        app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
        let watchs = app.wound_unix();
        let first = app.open_watch().unwrap().watch.id.clone();
        let Ok(Some(lib)) = &mut app.library else {
            panic!("no library")
        };
        lib.add(&library::Watch::new("Diver")).unwrap();
        let next = lib.find("Diver").unwrap().watch.id.clone();
        wind_watch(&mut app, &next, guided::unix_now() - 3.0 * 3600.0);
        app.pick_unsorted();
        if way == "before" {
            app.set_wound(watchs);
        }
        begin_take(&mut app, &base.join("live"));
        let _tx = queued_capture(&mut app, &base);
        app.stop_listening();
        save_and_settle(&mut app);
        app.move_take(&saved_at(&app), &first);
        match way {
            "given first" => app.pick_wind(WindPick::HoursBefore(5.0)),
            "not given" => {
                // The watch wound since: that stays, and the pick is the
                // take's alone (#4187).
                wind_watch(&mut app, &first, guided::unix_now() - 4.0 * 3600.0);
                app.pick_wind(WindPick::NotGiven);
            }
            _ => {}
        }
        let (there, then) = match way {
            "not given" => (None, Some(3.0)),
            _ => (Some(5.0), Some(5.0)),
        };
        // A save after it says so too.
        app.set_masked(vec![(0.2, 0.4)]);
        save_and_settle(&mut app);
        let wind = |app: &TimegrapherApp| {
            let (m, _) = read_manifest(&saved_at(app)).unwrap().unwrap();
            (app.take_wind_h(), full_wind::take_wind_h(&m))
        };
        assert_eq!(wind(&app), (there, there), "{way}");
        app.move_take(&saved_at(&app), &next);
        assert_eq!(app.open_watch().unwrap().watch.id, next);
        let what = format!("{way}: {:?}", app.message);
        assert_eq!(wind(&app), (then, then), "{what}");
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Quick Listen's take given to the wrong watch with Keep in a Watch,
/// then moved to the right one, straight or by way of Unsorted Takes, has
/// that one's wind and is read as it was recorded (#4344): stopped or
/// heard, kept in Unsorted Takes or not at all before, or not filed yet.
#[test]
fn a_quick_listen_kept_in_the_wrong_watch_moves_on_as_recorded() {
    for way in ["filed", "unsaved", "heard", "waiting", "masked"] {
        let waits = way == "waiting" || way == "masked";
        for by_unsorted in [false, true] {
            if waits && by_unsorted {
                continue; // It is there.
            }
            let what = format!("{way}, {by_unsorted}");
            let (mut app, base) = with_watch(&format!("4344-{way}-{by_unsorted}"), "Pepsi");
            app.set_wound(Some(guided::unix_now() - 5.0 * 3600.0));
            let mut w = app.open_watch().unwrap().watch.clone();
            w.calibre = Some("Rolex 3235".into());
            let wrong = w.id.clone();
            let Ok(Some(lib)) = &mut app.library else {
                panic!("no library")
            };
            lib.update(&w).unwrap();
            lib.add(&library::Watch::new("Diver")).unwrap();
            let right = lib.find("Diver").unwrap().watch.id.clone();
            wind_watch(&mut app, &right, guided::unix_now() - 3.0 * 3600.0);
            app.pick_unsorted();
            begin_take(&mut app, &base.join("live"));
            let _tx = queued_capture(&mut app, &base);
            app.bench.recording.quick_listen = true;
            if way == "heard" {
                app.keep_in_watch(&wrong);
                app.save_again();
                app.wait_for_save();
                app.stop_listening();
                app.save_again();
            } else {
                app.stop_listening();
                if way != "unsaved" {
                    app.save_again();
                    app.wait_for_save();
                }
                if waits {
                    // Its filing waits for what reads it (#4300).
                    app.pick_with_wind(&wrong);
                    app.bench.take.watch = w.name.clone();
                    app.take_watch_details(&w);
                    app.note_settings();
                    app.save_again();
                } else {
                    app.keep_in_watch(&wrong);
                }
            }
            app.wait_for_save();
            let at = |app: &TimegrapherApp| {
                let saved = app.bench.session.saved_to().map(Path::to_path_buf);
                let at = saved.or_else(|| app.take_on_show());
                at.unwrap_or_else(|| panic!("{what}: {:?}", app.message))
            };
            let setup = |app: &TimegrapherApp| {
                let (m, _) = read_manifest(&at(app)).unwrap().unwrap();
                let auto = timegrapher_core::set_rate::recorded_on_auto(&at(app));
                let set = (m.calibre.clone(), m.lift, m.lift_known, m.bph);
                (set, auto, full_wind::take_wind_h(&m))
            };
            let calibre = Some("Rolex 3235".to_string());
            let wrongs = (calibre, Some(55.0), Some(true), Some(28_800));
            assert_eq!(setup(&app), (wrongs, false, Some(5.0)), "{what}");
            if way == "masked" {
                // Moved with a mask not saved: the save after it keeps the
                // right watch's wind too.
                app.bench.take.masked = vec![(1.0, 2.0)];
                assert!(app.metadata_unsaved());
                app.move_take(&at(&app), &right);
                app.save_again();
                app.wait_for_save();
                assert!(!app.metadata_unsaved(), "{:?}", app.message);
                assert_eq!(setup(&app).2, Some(3.0), "{what}");
            }
            let moves = if way == "masked" {
                &[][..]
            } else {
                &["", &right[..]]
            };
            for id in moves.iter().skip(usize::from(!by_unsorted)) {
                app.watches_view.take_readings.wait();
                app.move_take(&at(&app), id);
                let began = Instant::now();
                // Where the Stop is still read, it moves after.
                while !app.watches_view.moves_waiting.is_empty()
                    || app.bench.recording.batch.is_some()
                {
                    app.move_when_read();
                    assert!(began.elapsed().as_secs() < 60, "still opening");
                    app.poll();
                    std::thread::sleep(Duration::from_millis(5));
                }
                let wind = (!id.is_empty()).then_some(3.0);
                let recorded = (None, Some(52.0), Some(false), None);
                let got = setup(&app);
                assert_eq!(got, (recorded, true, wind), "{what}: {:?}", app.message);
                let take = &app.bench.take;
                assert_eq!((take.lift_deg, take.bph), (52.0, None), "{what}, {id}");
                let words = app.wind_field().words.value;
                let given = words == "Began 3.0 h after full";
                assert_eq!(given, wind.is_some(), "{what}, {id}: {words}");
            }
            app.bench.session.discard_recording();
            let _ = std::fs::remove_dir_all(&base);
        }
    }
}

/// A take begun on the watch "Tank", which sets nothing, or for "waiting"
/// on none, and the ids of that watch and of "Wrong", for the test below.
fn begun_beside_a_wrong_watch(way: &str) -> (TimegrapherApp, PathBuf, String, String) {
    let (mut app, base) = with_watch(&format!("4360-{way}"), "Tank");
    let tank = app.open_watch().unwrap().watch.id.clone();
    let mut wrong = library::Watch::new("Wrong");
    match way {
        "picked" => wrong.bph = Some(28_800),
        _ => wrong.calibre = Some("Rolex 3235".into()),
    }
    if way == "known" {
        app.set_calibre("Rolex 3135".into());
    }
    let Ok(Some(lib)) = &mut app.library else {
        panic!("no library")
    };
    lib.add(&wrong).unwrap();
    let wrong = lib.find("Wrong").unwrap().watch.id.clone();
    if way == "waiting" {
        wind_watch(&mut app, &tank, guided::unix_now() - 3.0 * 3600.0);
        wind_watch(&mut app, &wrong, guided::unix_now() - 5.0 * 3600.0);
        app.pick_unsorted();
    }
    begin_take(&mut app, &base.join("live"));
    app.bench.recording.quick_listen = way == "waiting";
    (app, base, tank, wrong)
}

/// The folder of the take the session on show saved.
fn saved_at(app: &TimegrapherApp) -> PathBuf {
    let saved = app.bench.session.saved_to().map(Path::to_path_buf);
    saved.unwrap_or_else(|| panic!("not saved: {:?}", app.message))
}

/// Until that take can move: after its last save and the read at Stop.
fn settle(app: &mut TimegrapherApp) {
    let began = Instant::now();
    while app.take_refusal(&saved_at(app), false).is_some() {
        assert!(began.elapsed().as_secs() < 60, "{:?}", app.message);
        app.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    app.watches_view.take_readings.wait();
}

/// That take saved again.
fn save_and_settle(app: &mut TimegrapherApp) {
    app.save_again();
    app.wait_for_save();
    settle(app);
}

/// The calibre, the lift angle, whether it is known, and the beat rate the
/// bench on show reads with.
fn read_at(app: &TimegrapherApp) -> (String, f64, bool, Option<u32>) {
    let take = &app.bench.take;
    let known = app.lift_known();
    (take.calibre.clone(), take.lift_deg, known, take.bph)
}

/// The watch `id` given to the take on show, not filed under it.
fn given_watch(app: &mut TimegrapherApp, id: &str) {
    app.pick_with_wind(id);
    let w = app.open_watch().unwrap().watch.clone();
    app.bench.take.watch = w.name.clone();
    app.take_watch_details(&w);
    app.note_settings();
}

/// A take just stopped, with a mask not saved yet, moved to a wrong watch
/// and back, or on to Unsorted Takes, is read and saved again as it was
/// recorded, the mask with it (#4360): also saved again while in the wrong
/// watch, or where that watch's settings couldn't be written in it. A known
/// 52° is known again. A lift angle picked and not saved stays, where no
/// watch sets one. One given the wrong watch and not filed under it yet has
/// the next one's wind too.
#[test]
fn a_stopped_take_not_saved_since_moves_back_as_recorded() {
    for way in [
        "back",
        "unsorted",
        "saved there",
        "unwritten",
        "unwritten, unsorted",
        "known",
        "picked",
        "waiting",
    ] {
        let (mut app, base, tank, wrong) = begun_beside_a_wrong_watch(way);
        let _tx = queued_capture(&mut app, &base);
        app.stop_listening();
        save_and_settle(&mut app);
        app.set_masked(vec![(0.2, 0.4)]);
        if way == "picked" {
            app.set_lift(47.0);
        }
        let move_to = |app: &mut TimegrapherApp, id: &str| {
            settle(app);
            assert!(app.metadata_unsaved(), "{way}: the mask is still to save");
            app.move_take(&saved_at(app), id);
        };
        let recorded = read_at(&app);
        let file = saved_at(&app).join(MANIFEST);
        let text = std::fs::read_to_string(&file).unwrap();
        if way.starts_with("unwritten") {
            std::fs::write(&file, "not a session file").unwrap();
        }
        if way == "waiting" {
            // Its filing waits for what reads it (#4300).
            given_watch(&mut app, &wrong);
            save_and_settle(&mut app);
            app.set_masked(vec![(0.2, 0.5)]);
        } else {
            move_to(&mut app, &wrong);
        }
        let wrongs = match way {
            "picked" => (String::new(), 47.0, true, Some(28_800)),
            _ => ("Rolex 3235".to_string(), 55.0, true, Some(28_800)),
        };
        assert_eq!(read_at(&app), wrongs, "{way}: {:?}", app.message);
        if way.starts_with("unwritten") {
            std::fs::write(saved_at(&app).join(MANIFEST), &text).unwrap();
        }
        if way == "saved there" {
            save_and_settle(&mut app);
            app.set_masked(vec![(0.2, 0.5)]);
        }
        move_to(&mut app, if way.ends_with("unsorted") { "" } else { &tank });
        assert_eq!(read_at(&app), recorded, "{way}: {:?}", app.message);
        assert!(app.metadata_unsaved(), "{way}: the mask is still to save");
        app.save_again();
        app.wait_for_save();
        let (m, entries) = read_manifest(&saved_at(&app)).unwrap().unwrap();
        let wind = (way == "waiting").then_some(3.0);
        assert_eq!(full_wind::take_wind_h(&m), wind, "{way}");
        let (calibre, lift, known, bph) = recorded;
        assert_eq!(m.calibre.unwrap_or_default(), calibre, "{way}");
        assert_eq!((m.lift, m.lift_known), (Some(lift), Some(known)), "{way}");
        assert_eq!(m.bph, bph, "{way}");
        assert_eq!(entries[0].masked.len(), 1, "{way}");
        let auto = timegrapher_core::set_rate::recorded_on_auto(&saved_at(&app));
        assert_eq!(auto, bph.is_none(), "{way}");
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// What is picked on the card, and is the watch's too, stays with a stopped
/// take moved on before it is saved, as it does once saved: a calibre, or a
/// lift angle and a beat rate (Walter 299 on #4360).
#[test]
fn a_pick_not_saved_yet_moves_on_with_its_take() {
    for (n, (calibre, saved)) in [(true, true), (true, false), (false, true), (false, false)]
        .into_iter()
        .enumerate()
    {
        let (mut app, base) = with_watch(&format!("4360-pick-{n}"), "Diver");
        let Ok(Some(lib)) = &mut app.library else {
            panic!("no library")
        };
        lib.add(&library::Watch::new("Field")).unwrap();
        let field = lib.find("Field").unwrap().watch.id.clone();
        begin_take(&mut app, &base.join("live"));
        let _tx = queued_capture(&mut app, &base);
        app.stop_listening();
        save_and_settle(&mut app);
        let picked = if calibre {
            app.pick_calibre("Rolex 3235".into());
            // The card leaves the watch's calibre to Edit Watch.
            let mut w = app.open_watch().unwrap().watch.clone();
            w.calibre = Some("Rolex 3235".into());
            let Ok(Some(lib)) = &mut app.library else {
                panic!("no library")
            };
            lib.update(&w).unwrap();
            ("Rolex 3235".to_string(), 55.0, true, None)
        } else {
            app.pick_lift(47.0);
            app.pick_bph(Some(21_600));
            let w = &app.open_watch().unwrap().watch;
            assert_eq!((w.lift, w.bph), (Some(47.0), Some(21_600)), "the watch's");
            (String::new(), 47.0, true, Some(21_600))
        };
        assert_eq!(read_at(&app), picked);
        assert!(app.metadata_unsaved());
        if saved {
            app.save_again();
            app.wait_for_save();
        }
        for id in [&field[..], ""] {
            settle(&mut app);
            app.move_take(&saved_at(&app), id);
            assert_eq!(read_at(&app), picked, "{saved}, {id}");
            assert_eq!(app.metadata_unsaved(), !saved, "{id}");
        }
        app.save_again();
        app.wait_for_save();
        let (m, _) = read_manifest(&saved_at(&app)).unwrap().unwrap();
        let filed = (m.calibre.unwrap_or_default(), m.lift, m.lift_known, m.bph);
        let (calibre, lift, known, bph) = picked;
        assert_eq!(filed, (calibre, Some(lift), Some(known), bph), "{saved}");
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Another tab with the watch a take leaves keeps that watch's settings,
/// with a take of its own given the watch too: only the tab holding the take
/// moved lets go of them (Vernon 421 on #4360).
#[test]
fn a_take_moved_out_of_a_watch_leaves_another_tab_on_it_alone() {
    for own_take in [false, true] {
        let way = format!("tab-{own_take}");
        let (mut app, base, tank, wrong) = begun_beside_a_wrong_watch(&way);
        let recorded = read_at(&app);
        let _tx = queued_capture(&mut app, &base);
        app.stop_listening();
        save_and_settle(&mut app);
        app.set_masked(vec![(0.2, 0.4)]);
        settle(&mut app);
        app.move_take(&saved_at(&app), &wrong);
        app.add_station();
        assert_eq!(app.add_bench(1), Some(1));
        let other = |a: &mut TimegrapherApp| {
            if own_take {
                a.pick_unsorted();
                begin_take(a, &base.join("other"));
                given_watch(a, &wrong);
            } else {
                a.pick_watch(&wrong);
            }
            read_at(a)
        };
        let before = app.with_bench(1, other).unwrap();
        assert_eq!(before, ("Rolex 3235".into(), 55.0, true, Some(28_800)));
        settle(&mut app);
        assert!(app.metadata_unsaved(), "the mask is still to save");
        app.move_take(&saved_at(&app), &tank);
        assert_eq!(read_at(&app), recorded, "{own_take}: {:?}", app.message);
        let after = app.with_bench(1, |a| read_at(a)).unwrap();
        assert_eq!(after, before, "{own_take}");
        app.bench.session.discard_recording();
        app.with_bench(1, |a| a.bench.session.discard_recording());
        let _ = std::fs::remove_dir_all(&base);
    }
}
