//! The calibre menu's search, drawn headless.

use super::*;

/// Shapes' words, drawn by one frame.
fn texts(out: &egui::FullOutput) -> Vec<String> {
    let mut t = Vec::new();
    for s in &out.shapes {
        if let egui::Shape::Text(x) = &s.shape {
            t.push(x.galley.text().to_string());
        }
    }
    t
}

/// One frame of a 300 pt wide Calibre menu in a `screen` sized window.
fn frame(
    ctx: &egui::Context,
    screen: egui::Rect,
    c: &mut Calibres,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(300.0);
                c.picker(ui, "", None);
            });
        },
    )
}

/// A click on the menu's button, at the top of the panel.
fn click_the_button(ctx: &egui::Context, screen: egui::Rect, c: &mut Calibres) {
    let at = egui::pos2(60.0, 18.0);
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(ctx, screen, c, vec![]);
    frame(
        ctx,
        screen,
        c,
        vec![egui::Event::PointerMoved(at), press(true)],
    );
    frame(ctx, screen, c, vec![press(false)]);
}

#[test]
fn the_calibre_menu_searches_every_calibre() {
    let mut c = Calibres::in_memory();
    // One the short list doesn't hold, so only a search finds it.
    let rare = calibres::all().iter().find(|x| !x.common).unwrap();
    assert!(!c.in_short(rare));
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 800.0));
    let frame = |c: &mut Calibres, events: Vec<egui::Event>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(300.0);
                    c.picker(ui, "", None);
                });
            },
        )
    };
    frame(&mut c, vec![]);
    // The menu's button, at the top of the panel.
    let at = egui::pos2(60.0, 18.0);
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut c, vec![egui::Event::PointerMoved(at), press(true)]);
    frame(&mut c, vec![press(false)]);
    let open = frame(&mut c, vec![]);
    assert!(
        texts(&open).iter().any(|t| t == "Search every calibre"),
        "{:?}",
        texts(&open)
    );
    frame(&mut c, vec![egui::Event::Text(rare.calibre.clone())]);
    let found = frame(&mut c, vec![]);
    // Its name and maker, then its lift where the list gives one (#2339).
    let want = line_text(
        Entry::Table(rare),
        format!(
            "{} · {}",
            calibre_page::marked(rare, &rare.calibre),
            rare.maker
        ),
    );
    assert!(
        texts(&found).contains(&want),
        "{want} not in {:?}",
        texts(&found)
    );
}

/// Rows sharing a number can give lifts degrees apart, so each row in the
/// menu says its own (#2339): every "3235" row a search lists ends in its
/// lift angle, and a row without one says none.
#[test]
fn each_calibre_in_the_menu_shows_its_lift_angle() {
    let mut c = Calibres::in_memory();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 800.0));
    click_the_button(&ctx, screen, &mut c);
    frame(&ctx, screen, &mut c, vec![egui::Event::Text("3235".into())]);
    let shown = texts(&frame(&ctx, screen, &mut c, vec![]));
    let rows: Vec<&Calibre> = calibres::all()
        .iter()
        .filter(|x| x.calibre.contains("3235") && x.escapement.is_none())
        .collect();
    assert!(rows.len() >= 2, "the list has one 3235: {rows:?}");
    let mut lifts = Vec::new();
    for r in rows {
        let lift = r.lift_angle_deg.expect("every 3235 row gives its lift");
        let lift_text = calibre_page::lift_angle_text(lift);
        let name = format!("{} · {}", calibre_page::marked(r, &r.calibre), r.maker);
        // A name already stating its lift says it once.
        let want = if names_its_lift(&r.calibre, &lift_text) {
            name
        } else {
            format!("{name} · {lift_text}")
        };
        assert!(shown.contains(&want), "{want} not in {shown:?}");
        lifts.push(lift);
    }
    // The row named with its lift says it once, whole (Hugh, #2352).
    assert!(
        shown.iter().any(|t| t == "Rolex 3235 (53°) · Rolex"),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|t| t.contains("(53°) · Rolex · 53°")));
    // The rows this was raised for differ: the menu tells them apart.
    assert!(lifts.iter().any(|l| *l != lifts[0]), "{lifts:?}");
    let bare = calibres::all()
        .iter()
        .find(|x| x.lift_angle_deg.is_none() && x.escapement.is_none())
        .expect("a row without a lift");
    assert_eq!(line_text(Entry::Table(bare), "x".into()), "x");
}

#[test]
fn manage_calibres_stays_in_view_under_a_long_short_list() {
    let mut c = Calibres::in_memory();
    for x in calibres::all() {
        c.set_short(&x.calibre, true);
    }
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0));
    let frame = |c: &mut Calibres, events: Vec<egui::Event>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(300.0);
                    c.picker(ui, "", None);
                });
            },
        )
    };
    frame(&mut c, vec![]);
    let at = egui::pos2(60.0, 18.0);
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut c, vec![egui::Event::PointerMoved(at), press(true)]);
    frame(&mut c, vec![press(false)]);
    for _ in 0..10 {
        frame(&mut c, vec![]);
    }
    let open = frame(&mut c, vec![]);
    // Drawn, and inside what its clip lets the eye see.
    let seen = open.shapes.iter().any(|s| match &s.shape {
        egui::Shape::Text(x) if x.galley.text() == "Manage Calibres…" => {
            let r = x.visual_bounding_rect();
            s.clip_rect.contains_rect(r) && screen.contains_rect(r)
        }
        _ => false,
    });
    assert!(seen, "Manage Calibres… scrolled out of view");
}

/// Where "Manage Calibres…" sits when its clip lets the eye see it whole.
fn manage_seen_at(out: &egui::FullOutput) -> Option<f32> {
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(x) if x.galley.text() == "Manage Calibres…" => {
            let r = x.visual_bounding_rect();
            s.clip_rect.contains_rect(r).then_some(r.top())
        }
        _ => None,
    })
}

#[test]
fn the_calibre_menu_keeps_its_height_after_a_search() {
    // egui sizes a menu from its last frame, so a search listing few or no
    // calibres once left the menu that small, Manage Calibres… cut off,
    // until the app restarted.
    let mut c = Calibres::in_memory();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let settle = |c: &mut Calibres, events: Vec<egui::Event>| {
        frame(&ctx, screen, c, events);
        for _ in 0..4 {
            frame(&ctx, screen, c, vec![]);
        }
        frame(&ctx, screen, c, vec![])
    };
    click_the_button(&ctx, screen, &mut c);
    let open = settle(&mut c, vec![]);
    let first = manage_seen_at(&open).expect("Manage Calibres… in view when the menu opens");
    let backspace = |pressed| egui::Event::Key {
        key: egui::Key::Backspace,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    };
    // A few matches, then none at all, each typed and then wiped out.
    for typed in ["289", "zzzq"] {
        for ch in typed.chars() {
            let during = settle(&mut c, vec![egui::Event::Text(ch.to_string())]);
            assert_eq!(
                manage_seen_at(&during),
                Some(first),
                "the menu changed height searching {typed:?}"
            );
        }
        for _ in typed.chars() {
            frame(&ctx, screen, &mut c, vec![backspace(true)]);
            settle(&mut c, vec![backspace(false)]);
        }
        let cleared = settle(&mut c, vec![]);
        assert!(
            texts(&cleared).iter().any(|t| t == "Short List"),
            "the search {typed:?} was not wiped out"
        );
        assert_eq!(
            manage_seen_at(&cleared),
            Some(first),
            "the menu stayed small after searching {typed:?}"
        );
    }
}

/// Where `words` is drawn, if anywhere.
fn drawn_at(out: &egui::FullOutput, words: &str) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(x) if x.galley.text() == words => Some(x.visual_bounding_rect()),
        _ => None,
    })
}

fn key(k: egui::Key) -> Vec<egui::Event> {
    let e = |pressed| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    };
    vec![e(true), e(false)]
}

fn click(at: egui::Pos2) -> Vec<egui::Event> {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(at), press(true), press(false)]
}

/// The search menu's rules (Peter, 5 Nov; docs/developer/design/design-guide.md,
/// "Search menus"): a click in its field keeps it open with the caret
/// there; Esc clears the text first and only then closes it; each open
/// starts with an empty search; ↓ and Enter pick from the list.
#[test]
fn a_click_in_the_calibre_search_keeps_the_menu_open() {
    let mut c = Calibres::in_memory();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let mut picked = None;
    let mut run = |c: &mut Calibres, events: Vec<egui::Event>| {
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(300.0);
                    if let Some(p) = c.picker(ui, "", None) {
                        picked = Some(p);
                    }
                });
            },
        );
        let settled = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(300.0);
                    c.picker(ui, "", None);
                });
            },
        );
        drop(out);
        settled
    };
    let open =
        |c: &mut Calibres,
         run: &mut dyn FnMut(&mut Calibres, Vec<egui::Event>) -> egui::FullOutput| {
            run(c, vec![]);
            run(c, click(egui::pos2(60.0, 18.0)))
        };
    let shown = open(&mut c, &mut run);
    let field = drawn_at(&shown, "Search every calibre").expect("the search field");
    // A click in the field: still open.
    let after = run(&mut c, click(field.center()));
    assert!(
        drawn_at(&after, "Search every calibre").is_some(),
        "closed by a click in its field"
    );
    // Typing goes into the field, still open.
    let typed = run(&mut c, vec![egui::Event::Text("2824".into())]);
    assert!(
        drawn_at(&typed, "Short List").is_none(),
        "a search lists its hits"
    );
    // A ⊗ clears it, keeping the menu open.
    let clear = drawn_at(&typed, "⊗").unwrap_or_else(|| panic!("{:?}", texts(&typed)));
    let cleared = run(&mut c, click(clear.center()));
    assert!(
        drawn_at(&cleared, "Short List").is_some(),
        "⊗ clears the search"
    );
    // Esc clears the text first, then closes.
    run(&mut c, vec![egui::Event::Text("2824".into())]);
    let esc = run(&mut c, key(egui::Key::Escape));
    assert!(
        drawn_at(&esc, "Short List").is_some(),
        "the first Esc clears the text"
    );
    let esc = run(&mut c, key(egui::Key::Escape));
    assert!(
        drawn_at(&esc, "Search every calibre").is_none(),
        "Esc on an empty field closes"
    );
    // Each open starts empty, with the caret in the field.
    run(&mut c, vec![egui::Event::Text("zzz".into())]);
    let again = open(&mut c, &mut run);
    assert!(
        drawn_at(&again, "Short List").is_some(),
        "a new open starts with no search"
    );
    // ↓ then Enter picks the second hit.
    let hits = run(&mut c, vec![egui::Event::Text("2824".into())]);
    let names: Vec<String> = texts(&hits)
        .into_iter()
        .filter(|t| t.contains(" · "))
        .collect();
    assert!(names.len() >= 2, "{names:?}");
    run(&mut c, key(egui::Key::ArrowDown));
    run(&mut c, key(egui::Key::Enter));
    let second = names[1].split(" · ").next().unwrap().to_string();
    assert_eq!(picked.as_deref(), Some(second.as_str()));
}

/// Tab and Shift+Tab stay within the open search menu: however often they
/// are pressed, the focus never reaches a control in the window behind.
#[test]
fn tab_stays_within_the_calibre_menu() {
    let mut c = Calibres::in_memory();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let behind = std::cell::RefCell::new(Vec::new());
    let run = |c: &mut Calibres, events: Vec<egui::Event>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(300.0);
                    let before = ui.button("Before").id;
                    c.picker(ui, "", None);
                    let after = ui.button("After").id;
                    *behind.borrow_mut() = vec![before, after];
                });
            },
        )
    };
    run(&mut c, vec![]);
    let at = egui::pos2(60.0, 18.0 + 26.0);
    let shown = (0..3).map(|_| run(&mut c, vec![])).last().unwrap();
    // The menu's button, under "Before".
    let button = shown
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(x) if x.galley.text() == "Not Set" => Some(x.visual_bounding_rect()),
            _ => None,
        })
        .map_or(at, |r| r.center());
    run(&mut c, click(button));
    let open = run(&mut c, vec![]);
    assert!(
        drawn_at(&open, "Search every calibre").is_some(),
        "the menu opened"
    );
    let field_focused = ctx.memory(|m| m.focused());
    assert!(field_focused.is_some(), "the caret is in the field");
    // A search with no hit: the field, its ⊗ and Manage Calibres… are all
    // the menu holds, so a few Tabs run past its end.
    run(&mut c, vec![egui::Event::Text("zzzq".into())]);
    for shift in [true, false] {
        for n in 0..8 {
            let tab = |pressed| egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers {
                    shift,
                    ..Default::default()
                },
            };
            run(&mut c, vec![tab(true), tab(false)]);
            let focused = ctx.memory(|m| m.focused());
            assert!(
                focused.is_none_or(|f| !behind.borrow().contains(&f)),
                "Tab {n} (shift {shift}) reached the window behind"
            );
        }
    }
}

/// Enter straight after opening keeps the calibre picked: the highlight
/// starts on it (Walter's walk of #1192: it picked Not Set and wiped the
/// watch's calibre). Esc on the empty field closes the menu alone: a
/// dialog behind it never sees the key.
#[test]
fn enter_on_opening_keeps_the_calibre_and_esc_stays_in_the_menu() {
    let mut c = Calibres::in_memory();
    let current = calibres::all()
        .iter()
        .find(|x| c.in_short(x))
        .expect("a calibre on the short list")
        .calibre
        .clone();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let picked = std::cell::RefCell::new(None);
    let esc_behind = std::cell::Cell::new(false);
    let enter_behind = std::cell::Cell::new(false);
    let run = |c: &mut Calibres, events: Vec<egui::Event>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(300.0);
                    if let Some(p) = c.picker(ui, &current, None) {
                        *picked.borrow_mut() = Some(p);
                    }
                    esc_behind.set(ui.input(|i| i.key_pressed(egui::Key::Escape)));
                    enter_behind.set(ui.input(|i| i.key_pressed(egui::Key::Enter)));
                });
            },
        )
    };
    run(&mut c, vec![]);
    run(&mut c, click(egui::pos2(60.0, 18.0)));
    run(&mut c, vec![]);
    run(&mut c, key(egui::Key::Enter));
    assert_eq!(picked.borrow().as_deref(), Some(current.as_str()));
    // Walter's walk: the New Watch form behind took that Enter as Add Watch.
    assert!(
        !enter_behind.get(),
        "the window behind saw the menu's Enter"
    );
    // Again, and Esc on the empty field.
    run(&mut c, vec![]);
    run(&mut c, vec![]);
    run(&mut c, click(egui::pos2(60.0, 18.0)));
    let open = run(&mut c, vec![]);
    assert!(
        drawn_at(&open, "Search every calibre").is_some(),
        "open again"
    );
    run(&mut c, key(egui::Key::Escape));
    assert!(!esc_behind.get(), "the window behind saw the menu's Esc");
    let shut = run(&mut c, vec![]);
    assert!(
        drawn_at(&shut, "Search every calibre").is_none(),
        "Esc closed the menu"
    );
}

/// Trevor's HOLD on #1192: with the current calibre in none of the menu's
/// lists, Enter on opening lights and picks nothing; ↓ then lights the
/// first item, and Enter picks it.
#[test]
fn enter_on_opening_picks_nothing_when_the_calibre_isnt_listed() {
    let mut c = Calibres::in_memory();
    let current = calibres::all()
        .iter()
        .find(|x| !c.in_short(x))
        .expect("a calibre off the short list")
        .calibre
        .clone();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let picked = std::cell::RefCell::new(None);
    let run = |c: &mut Calibres, events: Vec<egui::Event>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(300.0);
                    if let Some(p) = c.picker(ui, &current, None) {
                        *picked.borrow_mut() = Some(p);
                    }
                });
            },
        )
    };
    run(&mut c, vec![]);
    run(&mut c, click(egui::pos2(60.0, 18.0)));
    run(&mut c, vec![]);
    run(&mut c, vec![]);
    run(&mut c, key(egui::Key::Enter));
    run(&mut c, vec![]);
    assert_eq!(
        picked.borrow().as_deref(),
        None,
        "Enter picked {current}'s replacement"
    );
    let open = run(&mut c, vec![]);
    assert!(
        drawn_at(&open, "Search every calibre").is_some(),
        "the menu stays open"
    );
    // Trevor's HOLD: a search cleared by Esc lights nothing again.
    run(&mut c, vec![egui::Event::Text("2824".into())]);
    run(&mut c, vec![]);
    run(&mut c, key(egui::Key::Escape));
    run(&mut c, vec![]);
    run(&mut c, key(egui::Key::Enter));
    run(&mut c, vec![]);
    assert_eq!(picked.borrow().as_deref(), None, "Enter after Esc picked");
    let open = run(&mut c, vec![]);
    assert!(
        drawn_at(&open, "Search every calibre").is_some(),
        "the menu stays open after Esc and Enter"
    );
    run(&mut c, key(egui::Key::ArrowDown));
    run(&mut c, key(egui::Key::Enter));
    assert_eq!(
        picked.borrow().as_deref(),
        Some(""),
        "↓ lights Not Set first"
    );
}

/// Walter's walk of #1194: the second New Watch of a session drew its
/// Calibre menu behind the dialog, since egui lifts the dialog on the
/// same press that opens the menu. Each time, the menu is on top.
#[test]
fn a_dialogs_calibre_menu_opens_above_it_every_time() {
    let mut c = Calibres::in_memory();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let input = |events| egui::RawInput {
        screen_rect: Some(screen),
        events,
        ..Default::default()
    };
    for round in 0..3 {
        let mut f = crate::watches::Form {
            watch: timegrapher_core::library::Watch::new("Test"),
            new: true,
            error: None,
        };
        let mut run = |events: Vec<egui::Event>| {
            ctx.run(input(events), |ctx| {
                egui::CentralPanel::default().show(ctx, |_ui| {});
                let _ = crate::watches::form(ctx, &mut f, &mut c);
                crate::theme::popups_above_dialogs(ctx);
            })
        };
        run(vec![]);
        let out = run(vec![]);
        let at = drawn_at(&out, "Not Set").expect("the Calibre button");
        run(click(at.center() + egui::vec2(100.0, 0.0)));
        run(vec![]);
        let out = run(vec![]);
        let search = drawn_at(&out, "Search every calibre").expect("the menu open");
        assert_ne!(
            ctx.layer_id_at(search.center()).map(|l| l.id),
            Some(egui::Id::new("watch form")),
            "round {round}: the dialog covers its Calibre menu"
        );
        // Walter's walk of #1200: the caret is in the search, so typing
        // searches at once.
        run(vec![egui::Event::Text("2824".into())]);
        let out = run(vec![]);
        assert!(
            drawn_at(&out, "2824").is_some(),
            "round {round}: typing didn't reach the search"
        );
        let title = drawn_at(&out, "New Watch").expect("the dialog's title");
        run(click(title.center()));
        run(vec![]);
        // The dialog closed: frames without it.
        for _ in 0..2 {
            let _ = ctx.run(input(vec![]), |ctx| {
                egui::CentralPanel::default().show(ctx, |_ui| {});
            });
        }
    }
}

/// The table's lift angle cell and the menu's line say how a calibre's
/// escapement is read: a co-axial's lift angle as a lever's and "Co-axial
/// (beta)" in the menu; one not read for, "Not supported yet" in both
/// (#1872, #2313; Vernon on #2319).
#[test]
fn the_table_and_menu_say_how_an_escapement_is_read() {
    let cal = Calibres::in_memory();
    let coaxial = cal.find("Omega 3861").unwrap().escapement();
    assert_eq!(lift_tag(coaxial), None);
    assert_eq!(
        menu_text("Omega 3861".into(), coaxial),
        "Omega 3861 · Co-axial (beta)"
    );
    let detent = calibres::Escapement {
        kind: "detent".into(),
        source: String::new(),
    };
    assert_eq!(lift_tag(Some(&detent)), Some("Not supported yet"));
    assert_eq!(
        menu_text("Chronometer".into(), Some(&detent)),
        "Chronometer · Not supported yet"
    );
    assert_eq!(lift_tag(None), None);
    assert_eq!(menu_text("ETA 2824-2".into(), None), "ETA 2824-2");
}

/// A name that already states its lift inside a longer bracket says it
/// once; a bracket elsewhere in a name keeps the lift (Trevor, #2352).
#[test]
fn a_name_stating_its_lift_says_it_once() {
    let line = |name: &str| {
        let c = calibres::all()
            .iter()
            .find(|c| c.calibre == name)
            .unwrap_or_else(|| panic!("{name} not in the table"));
        line_text(Entry::Table(c), c.calibre.clone())
    };
    assert_eq!(
        line("Citizen 20 (21,600 bph, 52°)"),
        "Citizen 20 (21,600 bph, 52°)"
    );
    assert_eq!(line("Rolex 3235 (53°)"), "Rolex 3235 (53°)");
    let miyota = calibres::all()
        .iter()
        .find(|c| c.calibre == "Miyota (Citizen) 9100")
        .expect("Miyota (Citizen) 9100 in the table");
    let lift = calibre_page::lift_angle_text(miyota.lift_angle_deg.expect("it gives a lift"));
    assert_eq!(
        line("Miyota (Citizen) 9100"),
        format!("Miyota (Citizen) 9100 · {lift}")
    );
    // No row names a lift other than its own, so none loses a lift it
    // doesn't state (a not-measured escapement shows its tag instead).
    for c in calibres::all().iter().filter(|c| c.escapement.is_none()) {
        if let Some(l) = c.lift_angle_deg {
            let t = line_text(Entry::Table(c), c.calibre.clone());
            assert!(t.contains(&calibre_page::lift_angle_text(l)), "{t}");
        }
    }
}

/// A co-axial, read for in beta (#2313), shows its lift and then its
/// beta tag: an Omega 8500 row gives 38°. An escapement not read for
/// keeps its tag in place of its lift (#1872), as the Manage Calibres
/// table does ([`lift_tag`]; adopted from #2352 on #2319).
#[test]
fn a_co_axial_shows_its_lift_and_its_beta_tag() {
    let c = calibres::all()
        .iter()
        .find(|c| c.calibre == "Omega 8500")
        .expect("Omega 8500 in the table");
    assert!(c.escapement.is_some() && c.lift_angle_deg.is_some());
    assert_eq!(
        line_text(Entry::Table(c), c.calibre.clone()),
        format!("Omega 8500 · 38° · {}", calibres::Escapement::COAXIAL_TAG)
    );
    // A table row lives as long as the table: one made here is leaked.
    let detent: &'static mut _ = Box::leak(Box::new(c.clone()));
    detent.escapement = Some(calibres::Escapement {
        kind: "detent".into(),
        source: String::new(),
    });
    assert_eq!(
        line_text(Entry::Table(detent), detent.calibre.clone()),
        format!("Omega 8500 · {}", calibres::Escapement::TAG)
    );
}

/// Where to click to open the menu named by the words drawn at `at`:
/// on the words, except the Beat Rate field's "Auto", whose menu is its
/// ▾, the field's right 24 px, here 12 px in from its right edge: the
/// field starts 10 px and the text box's 4 px margin left of its words
/// (Vernon 195 on #2950).
fn opens_at(button: &str, at: egui::Rect) -> egui::Pos2 {
    if button == "Auto" {
        egui::pos2(
            at.left() - 14.0 + crate::watches::FORM_BPH_W - 12.0,
            at.center().y,
        )
    } else {
        at.center()
    }
}

/// Astra's shakedown, #2377: in Edit Watch, one Escape in a drop-down or
/// menu closes only that, never the dialog and the edits typed into it,
/// and Return there never saves it. A second Escape, with nothing open,
/// is Cancel.
#[test]
fn keys_in_an_edit_watch_menu_stay_in_the_menu() {
    use timegrapher_core::library::{Field, FieldKind, Watch};
    let mut c = Calibres::in_memory();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    let input = |events| egui::RawInput {
        screen_rect: Some(screen),
        events,
        ..Default::default()
    };
    // (the button that opens it, words seen only while it is open)
    let menus = [
        ("Text", "Money"),
        ("Auto", "18000 bph"),
        ("Add Field", "Your Own…"),
        ("Not Set", "Search every calibre"),
    ];
    for (button, inside) in menus {
        let mut watch = Watch::new("Scratch");
        watch.notes = Some("Timing".into());
        watch.fields.push(Field {
            label: "Reference".into(),
            kind: FieldKind::Text,
            value: "R1".into(),
        });
        let mut f = crate::watches::Form {
            watch,
            new: false,
            error: None,
        };
        let mut run = |events: Vec<egui::Event>| {
            let mut act = None;
            let out = ctx.run(input(events), |ctx| {
                egui::CentralPanel::default().show(ctx, |_ui| {});
                act = crate::watches::form(ctx, &mut f, &mut c);
                crate::theme::popups_above_dialogs(ctx);
            });
            let kept = (f.watch.notes.clone(), f.watch.fields.len());
            (act, out, kept)
        };
        run(vec![]);
        let (_, out, _) = run(vec![]);
        let at = drawn_at(&out, button).unwrap_or_else(|| panic!("the {button} button"));
        run(click(opens_at(button, at)));
        run(vec![]);
        let (_, out, _) = run(vec![]);
        assert!(drawn_at(&out, inside).is_some(), "{button}: menu open");
        // Hugh's HOLD: Return with the menu open never saves the dialog.
        let (act, _, _) = run(key(egui::Key::Enter));
        assert!(act.is_none(), "{button}: Return saved the dialog");
        let (act, out, (notes, _)) = run(vec![]);
        assert!(act.is_none(), "{button}: the dialog saved after Return");
        assert!(
            drawn_at(&out, "Edit Watch").is_some(),
            "{button}: Return shut it"
        );
        assert_eq!(notes.as_deref(), Some("Timing"), "{button}");
        // The Calibre search takes Return itself and closes: open it again.
        if drawn_at(&out, inside).is_none() {
            run(click(opens_at(button, at)));
            run(vec![]);
            let (_, out, _) = run(vec![]);
            assert!(drawn_at(&out, inside).is_some(), "{button}: open again");
        }
        let (act, _, _) = run(key(egui::Key::Escape));
        assert!(act.is_none(), "{button}: Escape closed the dialog");
        let (act, out, (notes, fields)) = run(vec![]);
        assert!(act.is_none(), "{button}: the dialog closed after");
        assert!(
            drawn_at(&out, inside).is_none(),
            "{button}: menu still open"
        );
        assert!(
            drawn_at(&out, "Edit Watch").is_some(),
            "{button}: dialog gone"
        );
        assert_eq!(notes.as_deref(), Some("Timing"), "{button}");
        assert_eq!(fields, 1, "{button}");
        // Nothing open now: Escape is Cancel.
        let (act, _, _) = run(key(egui::Key::Escape));
        assert!(
            matches!(act, Some(crate::watches::FormAction::Cancel)),
            "{button}: the second Escape didn't cancel"
        );
        for _ in 0..2 {
            let _ = ctx.run(input(vec![]), |ctx| {
                egui::CentralPanel::default().show(ctx, |_ui| {});
            });
        }
    }
}

/// Trevor's HOLD on #2392: a dialog that went away with a menu open
/// leaves that behind, and the first Escape the next time it is shown
/// is still Cancel. The record counts only from the pass before.
#[test]
fn a_reshown_dialog_takes_its_first_escape() {
    use timegrapher_core::library::Watch;
    let mut c = Calibres::in_memory();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    let mut f = crate::watches::Form {
        watch: Watch::new("Scratch"),
        new: false,
        error: None,
    };
    let mut run = |show: bool, events: Vec<egui::Event>| {
        let mut act = None;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |_ui| {});
            if show {
                act = crate::watches::form(ctx, &mut f, &mut c);
            }
            crate::theme::popups_above_dialogs(ctx);
        });
        (act, out)
    };
    run(true, vec![]);
    let (_, out) = run(true, vec![]);
    let at = drawn_at(&out, "Auto").expect("the Beat Rate drop-down");
    run(true, click(opens_at("Auto", at)));
    run(true, vec![]);
    let (_, out) = run(true, vec![]);
    assert!(drawn_at(&out, "18000 bph").is_some(), "the drop-down open");
    // The dialog goes away with its drop-down open, and is shown later.
    for _ in 0..5 {
        run(false, vec![]);
    }
    let (act, _) = run(true, key(egui::Key::Escape));
    assert!(
        matches!(act, Some(crate::watches::FormAction::Cancel)),
        "the first Escape on a reshown dialog: {act:?}"
    );
}
