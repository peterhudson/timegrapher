//! A plan's Pause in the app (#4789), headless: nothing listens and no
//! take is made between its start and Resume; Resume's take, its position
//! and its hours; a plan run by hand, with no stand; the sheet's keys; a
//! plan left paused back at the next launch; and the pane, the sheet, the
//! status bar and the card at three window widths.

use super::super::plan_run::tests::{
    bench, four_steps, hear_run, hear_until, pane_lines, run_down_results, Bench, H, T0,
};
use super::super::test_plan_pane::tests::drawn_by;
use super::*;
use timegrapher_core::plan::{words, Plan, RunDownPositions, Step, Until, Wind};
use timegrapher_core::session::Position as CorePosition;

fn pause(full_wind: bool, each: bool, note: &str) -> Step {
    Step::Pause {
        full_wind,
        each,
        note: note.into(),
    }
}

fn plan(steps: Vec<Step>) -> Plan {
    Plan {
        name: "By Hand".into(),
        steps,
    }
}

/// Dial Up and Dial Down, a pause before each, `until` each ends.
fn two_by_hand(until: Until, note: &str) -> Plan {
    let two = RunDownPositions::Chosen(vec!["CH".into(), "CB".into()]);
    plan(vec![pause(true, true, note), Step::cycle(two, until)])
}

/// `plan` begun at `T0` on a station with no stand, its first step
/// listening, in stretches of 10 s after 2.
fn begun_by_hand(tag: &str, plan: Plan) -> Bench {
    let mut b = bench(tag, &[plan]);
    b.app.station_mut().stand = None;
    b.app.start_plan_at(T0);
    b.run_held_for(2.0, 10.0);
    b.until(T0, "the first step listens", |a| a.reserve_running());
    b
}

/// Its plan at the pause of step 2, an hour from `T0`, after 15 s heard.
fn paused_by_hand(tag: &str, note: &str) -> Bench {
    let mut b = begun_by_hand(tag, two_by_hand(Until::ForH { h: 1.0 }, note));
    hear_run(&mut b, 15, 0, T0);
    b.until(T0 + H, "the plan paused", |a| a.plan_paused().is_some());
    b.input = None;
    b
}

fn takes(b: &Bench) -> usize {
    let dir = b.watch_dir.join(library::TAKES);
    std::fs::read_dir(dir).map_or(0, |d| d.flatten().count())
}

fn wound(b: &Bench) -> Option<f64> {
    b.app.wound_unix()
}

/// A plan with no stand: Dial Up's hour, then the pause, with nothing
/// listening and no take made however long it lasts; Resume is the watch's
/// new wind and starts Dial Down's own take, its hours from Resume.
#[test]
fn a_pause_listens_to_nothing_and_resume_starts_a_new_take_on_a_new_wind() {
    let mut b = paused_by_hand("pause", "Note the dial time");
    assert_eq!(b.run().steps.len(), 3);
    let first = b.kept_take(0);
    assert_eq!(first.step, 1);
    assert_eq!(run_down_results(&b, 0).position, "DU");
    let made = takes(&b);
    for h in [1.1, 5.0, 40.0] {
        for _ in 0..5 {
            b.app.poll();
            b.app.plan_tick_at(T0 + h * H);
        }
        assert!(!b.app.running() && !b.app.opening_input());
        assert_eq!((b.app.plan_step(), takes(&b)), (Some(1), made));
    }
    assert!(b.app.plan_running(), "its input and its watch stay its own");
    assert_eq!(wound(&b), Some(T0));

    let at = T0 + 41.0 * H;
    b.app.plan_resume_at(at);
    b.until(at, "Dial Down listens", |a| a.reserve_running());
    assert_eq!(wound(&b), Some(at));
    assert_eq!(b.app.take_wound(), Some(at));
    assert_eq!(b.app.bench.take.position, Position::DialDown);
    assert!(b.app.plan_paused().is_none());
    hear_run(&mut b, 15, 0, at);
    b.until(at + H, "the plan ended", |a| !a.plan_running_at(at + H));
    assert_eq!(b.kept_take(2).step, 3);
    let down = run_down_results(&b, 2);
    assert_eq!(down.position, "DD");
    assert!(b.turns().is_empty(), "no stand was asked to turn");
}

/// A pause without Full Wind is no wind: the watch's own stays, and the
/// next take's hours run on from it.
#[test]
fn a_pause_without_full_wind_keeps_the_wind() {
    let steps = vec![
        Step::hold("CH", Some(H)),
        pause(false, false, ""),
        Step::hold("CB", Some(H)),
    ];
    let mut b = begun_by_hand("no-wind", plan(steps));
    hear_run(&mut b, 15, 0, T0);
    b.until(T0 + H, "paused", |a| a.plan_paused().is_some());
    assert_eq!(b.app.plan_paused().unwrap().todo, ["Put it in Dial Down."]);
    b.input = None;
    let at = T0 + 3.0 * H;
    b.app.plan_resume_at(at);
    b.until(at, "Dial Down listens", |a| a.reserve_running());
    assert_eq!((wound(&b), b.app.take_wound()), (Some(T0), Some(T0)));
}

/// By hand, a Cycle's whole visits are read as on a stand, so one that
/// ends on what they read ends: here at 300°, from a watch at 280°.
#[test]
fn a_cycle_put_in_place_by_hand_reads_its_visits() {
    let under = Until::VerticalsAtOrUnder { deg: 300.0 };
    let mut b = begun_by_hand(
        "by-hand-reads",
        plan(vec![Step::cycle(RunDownPositions::One("6H".into()), under)]),
    );
    assert_eq!(b.app.bench.take.position, Position::CrownLeft);
    let ended = hear_until(&mut b, 80, T0, |a| !a.reserve_running());
    assert!(ended, "{:?}", b.app.plan_reads(T0 + 80.0));
}

/// The watch stops in a step: the plan goes on to the next Full Wind pause,
/// the step between passed over, and Resume starts the one after it.
#[test]
fn a_watch_that_stops_goes_to_the_next_full_wind_pause() {
    let steps = vec![
        Step::hold("CH", Some(60.0 * H)),
        pause(false, false, ""),
        Step::hold("CB", Some(H)),
        pause(true, false, ""),
        Step::hold("CH", Some(H)),
    ];
    let mut b = begun_by_hand("stopped", plan(steps));
    hear_run(&mut b, 30, 1300, T0);
    b.until_within(T0 + 1400.0, "paused", 120, |a| a.plan_paused().is_some());
    assert_eq!(b.app.plan_step(), Some(3));
    let run = b.run().clone();
    assert!(run.steps[0].watch_stopped && run.steps[0].take.is_some());
    assert!(run.steps[1].began.is_none() && run.steps[2].began.is_none());
    assert_eq!(
        b.app.plan_paused().unwrap().title,
        "Paused After Step 1 of 5"
    );
    let rows = b.app.running_rows_at(T0 + 1400.0).unwrap().rows;
    assert_eq!(rows[2].state.as_deref(), Some("Skipped: the watch stopped"));
    b.input = None;
    let at = T0 + 2.0 * H;
    b.app.plan_resume_at(at);
    b.until(at, "the last step listens", |a| a.reserve_running());
    assert_eq!(b.app.plan_step(), Some(4));
}

/// With no stand Start Plan works where no step has to turn the watch,
/// and the pane says where to put it; it is greyed, as before, where one
/// has to.
#[test]
fn start_plan_without_a_stand_needs_a_pause_before_each_turn() {
    let hour = || Until::ForH { h: 1.0 };
    let six = || Step::cycle(RunDownPositions::CycleSix, hour());
    let why = |tag: &str, steps: Vec<Step>| {
        let mut b = bench(tag, &[plan(steps)]);
        assert_eq!(b.app.start_plan_why_not(), None, "on its stand");
        b.app.station_mut().stand = None;
        let why = b.app.start_plan_why_not();
        let lines = pane_lines(&mut b.app);
        let says = why.clone().unwrap_or_else(|| {
            "Wind the watch fully, put it in Dial Up, then Start Plan on the Listen card.".into()
        });
        assert!(lines.contains(&says), "{lines:?}");
        why
    };
    assert_eq!(why("hand-1", vec![pause(true, true, ""), six()]), None);
    assert_eq!(why("hand-2", vec![Step::hold("CH", Some(H))]), None);
    let refused = Some(words::NEEDS_STAND.to_string());
    assert_eq!(why("hand-3", vec![pause(true, false, ""), six()]), refused);
    assert_eq!(why("hand-4", vec![six()]), refused);
    let turn = vec![Step::hold("CH", Some(H)), Step::hold("CB", Some(H))];
    assert_eq!(why("hand-5", turn), refused);
    assert_eq!(why("hand-6", four_steps().steps), refused);
}

/// The frames of the app after `events`, the last one's texts and window
/// commands.
fn frame(
    b: &mut Bench,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    focused: bool,
) -> (Vec<String>, Vec<egui::ViewportCommand>, egui::FullOutput) {
    let mut events = Some(events);
    let mut commands = Vec::new();
    let mut last = None;
    for _ in 0..3 {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1400.0, 900.0),
            )),
            focused,
            events: events.take().unwrap_or_default(),
            ..Default::default()
        };
        eframe::App::raw_input_hook(&mut b.app, ctx, &mut raw);
        let mut shell = eframe::Frame::_new_kittest();
        let out = ctx.run(raw, |ctx| eframe::App::update(&mut b.app, ctx, &mut shell));
        commands.extend((out.viewport_output.values()).flat_map(|v| v.commands.iter().cloned()));
        last = Some(out);
    }
    let out = last.unwrap();
    let texts = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    (texts, commands, out)
}

fn key(key: egui::Key) -> Vec<egui::Event> {
    vec![egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }]
}

/// The sheet says what to do; Return doesn't press its Resume, and Esc is
/// Later: the plan stays paused, the sheet gone and the status bar and the
/// pane still saying so. Away from the window it asks for attention once.
#[test]
fn return_never_resumes_and_esc_is_later() {
    let title = "Paused After Step 1 of 3";
    let mut b = paused_by_hand("sheet-keys", "Note the dial time");
    let ctx = crate::app::tests::themed();
    let asks = |commands: &[egui::ViewportCommand]| {
        let ask = |c: &&egui::ViewportCommand| {
            matches!(c, egui::ViewportCommand::RequestUserAttention(_))
        };
        commands.iter().filter(ask).count()
    };
    let (texts, commands, _) = frame(&mut b, &ctx, Vec::new(), false);
    for line in [
        title,
        "W · By Hand",
        "Wind the watch fully.",
        "Put it in Dial Down.",
        "Note the dial time",
        "Resume starts step 3: Dial Down for 1 h.",
        "Paused for 0 s. Nothing is recorded until Resume.",
    ] {
        assert!(texts.iter().any(|t| t == line), "{line}: {texts:?}");
    }
    assert_eq!(asks(&commands), 1);
    let (texts, commands, _) = frame(&mut b, &ctx, key(egui::Key::Enter), false);
    assert_eq!(asks(&commands), 0, "asked once");
    assert!(texts.iter().any(|t| t == title), "Return left it open");
    assert!(b.app.plan_paused().is_some());
    // Under another sheet, Esc is not for it.
    b.app.settings_unread = Some("Kept as X".to_string());
    frame(&mut b, &ctx, Vec::new(), true);
    frame(&mut b, &ctx, key(egui::Key::Escape), true);
    b.app.settings_unread = None;
    let (texts, ..) = frame(&mut b, &ctx, Vec::new(), true);
    assert!(texts.iter().any(|t| t == title), "Esc closed the one below");
    let (texts, ..) = frame(&mut b, &ctx, key(egui::Key::Escape), true);
    assert!(!texts.iter().any(|t| t == title), "Esc closed it");
    assert!(b.app.plan_paused().is_some(), "still paused");
    let status = b.app.status_words();
    let said = "Paused. Wind the watch fully. Put it in Dial Down. Note the dial time";
    assert!(status.ends_with(said), "{status}");
    assert!(texts.iter().any(|t| t == words::RESUME), "{texts:?}");
}

/// Its Resume and its Later pressed.
#[test]
fn the_sheets_buttons_resume_and_put_it_off() {
    use crate::app::reserve_tests::press_on;
    let mut b = paused_by_hand("sheet-press", "");
    let ctx = crate::app::tests::themed();
    let (.., out) = frame(&mut b, &ctx, Vec::new(), true);
    let sheet = |b: &Bench| b.app.bench.test.plan_run.as_ref().unwrap().pause.sheet;
    assert!(sheet(&b));
    frame(&mut b, &ctx, press_on(&out, LATER), true);
    assert!(!sheet(&b) && b.app.plan_paused().is_some());
    b.app.bench.test.plan_run.as_mut().unwrap().pause.sheet = true;
    let (.., out) = frame(&mut b, &ctx, Vec::new(), true);
    frame(&mut b, &ctx, press_on(&out, words::RESUME), true);
    assert!(b.app.plan_paused().is_none());
    assert_eq!(b.app.plan_step(), Some(2));
}

/// The app stopped in a pause: the next launch has the plan paused still,
/// counting from when it paused, its sheet open and nothing listening, and
/// Resume goes on. Stopped in a Cycle the plan ends, as before (#3198).
#[test]
fn a_plan_left_paused_comes_back_paused_and_one_in_a_cycle_ends() {
    let mut b = paused_by_hand("comes-back", "Note the dial time");
    let id = b.run().id().to_string();
    // The app gone with no word, and launched on the same folder.
    b.app.bench.test.plan_run = None;
    b.app.bench.recording.listen_pending = true;
    b.app.scan_library();
    if let Ok(Some(l)) = &mut b.app.library {
        l.watches[0].watch.lift = Some(48.0);
    }
    let now = T0 + 9.0 * H;
    b.app.stop_cut_short_plans_at(now);
    assert!(b.app.bench.test.plan_run.is_none());
    b.app.restore_paused_plans_at(now);
    assert_eq!(b.run().id(), id);
    let says = b.app.plan_paused_at(now).unwrap();
    assert_eq!(says.title, "Paused After Step 1 of 3");
    let so_far = "Paused for 8 h 00 min. Nothing is recorded until Resume.";
    assert_eq!(says.so_far, so_far);
    assert!(says.todo.iter().any(|t| t == "Note the dial time"));
    let r = b.app.bench.test.plan_run.as_ref().unwrap();
    assert!(r.pause.sheet && !b.app.bench.recording.listen_pending);
    assert_eq!(b.app.bench.take.lift_deg, 48.0, "the watch's own");
    let tab = b.app.tab_hint(b.app.shown_at);
    assert!(tab.ends_with("Its test plan is paused."), "{tab}");
    // A second look finds nothing more.
    b.app.restore_paused_plans_at(now);
    b.app.plan_tick_at(now);
    assert!(!b.app.running() && !b.app.opening_input());
    b.app.plan_resume_at(now);
    b.until(now, "Dial Down listens", |a| a.reserve_running());

    // Now in a Cycle.
    b.app.bench.test.plan_run = None;
    b.app.scan_library();
    b.app.stop_cut_short_plans_at(now + H);
    b.app.restore_paused_plans_at(now + H);
    assert!(b.app.bench.test.plan_run.is_none());
    let Ok(Some(l)) = &b.app.library else {
        panic!("no library")
    };
    let kept = &l.find("W").unwrap().plan_runs;
    assert!(kept.iter().all(|r| r.stopped.is_some()));
}

/// A plan back after a restart in a pause with no new wind has the visits
/// it had, which a later step may read (Vernon 424 on #4801).
#[test]
fn a_plan_left_paused_comes_back_with_its_visits() {
    let one = |at: &str| {
        let at = RunDownPositions::One(at.into());
        Step::cycle(at, Until::ForH { h: 1.0 })
    };
    let steps = vec![one("CH"), pause(false, false, ""), one("CB")];
    let mut b = begun_by_hand("visits-back", plan(steps));
    hear_run(&mut b, 200, 0, T0);
    b.until_within(T0 + H, "paused", 120, |a| a.plan_paused().is_some());
    let reads = |b: &Bench| b.app.bench.test.plan_run.as_ref().unwrap().reads.clone();
    // The harness's sound runs a second ahead, so its first visit begins
    // before the wind, where no rule reads it and the run file keeps none.
    let mut before = reads(&b);
    before.retain(|r| r.visit_unix >= T0);
    assert!(before.len() > 10, "{}", before.len());
    b.app.bench.test.plan_run = None;
    b.app.scan_library();
    b.app.stop_cut_short_plans_at(T0 + 2.0 * H);
    b.app.restore_paused_plans_at(T0 + 2.0 * H);
    assert_eq!(reads(&b), before);
}

/// It comes back on the station it ran on, found by its name.
#[test]
fn a_plan_left_paused_comes_back_on_its_own_station() {
    let mut b = paused_by_hand("own-station", "");
    b.app.bench.test.plan_run = None;
    b.app.add_station();
    b.app.station_tabs_settled();
    let kept = |station: usize, name: String| pause::Kept {
        station,
        name,
        reads: Vec::new(),
    };
    let on = |a: &TimegrapherApp, k: &pause::Kept| {
        let b = a.bench_for_paused(Some(k)).unwrap();
        a.bench_at(b).station
    };
    let (one, two) = (b.app.station_title(0), b.app.station_title(1));
    assert_eq!(on(&b.app, &kept(0, one.clone())), 0);
    assert_eq!(on(&b.app, &kept(1, two.clone())), 1);
    assert_eq!(on(&b.app, &kept(0, two)), 1, "its name before its place");
    assert_eq!(on(&b.app, &kept(1, "Gone".into())), 1);
    assert_eq!(on(&b.app, &kept(7, "Gone".into())), 0);
    b.app.scan_library();
    b.app.restore_paused_plans_at(T0 + 2.0 * H);
    assert!(b.app.plan_paused().is_some(), "on station 1, of two");
}

/// Quitting in a pause asks nothing, as the plan comes back; Stop Plan in
/// one ends the plan, with no wind noted for the pause.
#[test]
fn a_paused_plan_quits_unasked_and_stop_plan_ends_it() {
    let mut b = paused_by_hand("quit", "");
    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    let root = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
    root.events.push(egui::ViewportEvent::Close);
    let mut waits = None;
    let _ = ctx.run(raw, |ctx| {
        waits.get_or_insert_with(|| b.app.quit_asks_about_tests(ctx));
    });
    assert_eq!(waits, Some(false));
    assert!(b.app.plan_paused().is_some());
    b.app.stop_plan_at(T0 + 2.0 * H);
    let run = b.run();
    assert!(run.stopped.is_some());
    assert_eq!(run.wound_unix(), T0);
    assert!(b.app.plan_paused().is_none() && !b.app.plan_running());
    assert_eq!(wound(&b), Some(T0));
}

/// With a 200-character message the pane, the status bar's button, the
/// sheet and the card are whole at 2560, 1000 and 800 wide: nothing runs
/// past the window, and the message isn't cut on the pane or the sheet.
#[test]
fn a_long_message_fits_at_every_window_width() {
    let note = "Take the watch off, note the time on its dial and "
        .repeat(4)
        .trim_end()
        .to_string();
    assert_eq!(note.len(), 199);
    let mut b = paused_by_hand("long", &note);
    for w in [2560.0, 1000.0, 800.0] {
        let whole = |texts: &[(String, egui::Rect)], has: &[&str]| {
            for (t, r) in texts {
                assert!(r.right() <= w + 0.5, "{t} to {} of {w}", r.right());
            }
            for h in has {
                assert!(texts.iter().any(|(t, _)| t.contains(h)), "{h} at {w}");
            }
        };
        let pane = drawn_by(&mut b.app, w, |a, ui| a.plan_pane(ui));
        whole(&pane, &[&note, words::RESUME, "Paused for", "Full Wind"]);
        let sheet = drawn_by(&mut b.app, w, |a, ui| a.plan_pause_sheet(ui.ctx(), false));
        whole(&sheet, &[&note, words::RESUME, LATER]);
        let bar = drawn_by(&mut b.app, w, |a, ui| a.status_bar(ui));
        assert!(bar.iter().any(|(t, _)| t == words::RESUME), "{bar:?}");
        // Its message is in a field, which scrolls.
        let mut card = drawn_by(&mut b.app, w, |a, ui| a.plans_page(ui));
        card.retain(|(t, _)| *t != note);
        whole(
            &card,
            &[
                "Before Each Position",
                words::IN_EACH_POSITION,
                "Runs as 3 steps · ends after step 3",
            ],
        );
        assert!(!card.iter().any(|(t, _)| t == "Settle"), "{card:?}");
    }
}

/// A card's edit that leaves Before Each Position with no Cycle of two
/// after it sets it back to Once; the kind menu's Pause starts at Once,
/// Full Wind, with no message, and a step made from a Pause takes the app's
/// times.
#[test]
fn a_pause_on_a_card_starts_at_once_and_goes_back_to_it() {
    let new = plan_cards::kinds((7.0, 70.0));
    assert_eq!(new[3], pause(true, false, ""));
    let mut p = two_by_hand(Until::Stops, "");
    p.settle_pauses();
    assert_eq!(p.steps[0], pause(true, true, ""));
    p.steps[1] = Step::positions_test(Wind::FullWind);
    let mut b = bench("card-each", &[p.clone()]);
    p.settle_pauses();
    b.app
        .card_asked("By Hand", plan_cards::CardAsk::Changed(p.clone()));
    assert_eq!(b.app.plans.list()[0].steps[0], pause(true, false, ""));
    let up = RunDownPositions::One(CorePosition::CH.code().into());
    p.steps[1] = Step::cycle(up, Until::Stops);
    p.settle_pauses();
    assert_eq!(p.steps[0], pause(true, false, ""));
}

/// A tab pasted into a Pause's message is a space, as core takes no other
/// (Felix 97 on #4801).
#[test]
fn a_tab_pasted_into_the_message_is_a_space() {
    let ctx = crate::app::tests::themed();
    let mut note = String::new();
    for paste in [false, true, false] {
        let events = match paste {
            true => vec![egui::Event::Paste("Set\tthe hands".into())],
            false => Vec::new(),
        };
        let raw = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                plan_cards::pause_note(ui, (0, 0), &mut note);
                let salt = egui::Id::new(("plan pause note", 0_usize, 0_usize));
                let field = ui.make_persistent_id(salt);
                ui.memory_mut(|m| m.request_focus(field));
            });
        });
    }
    assert_eq!(note, "Set the hands");
}

/// A pause on the station on show waits behind another's sheet that is
/// already up, so its Resume is not under a click meant for the other's
/// (Walter 305 on #4801).
#[test]
fn a_sheet_that_is_up_stays_until_it_is_answered() {
    let mut b = paused_by_hand("two-sheets", "");
    let ctx = crate::app::tests::themed();
    frame(&mut b, &ctx, Vec::new(), true);
    let first = b.app.shown_at;
    let up = |a: &TimegrapherApp, i: usize| {
        let r = a.bench_at(i).test.plan_run.as_ref();
        r.is_some_and(|r| r.pause.up)
    };
    assert!(up(&b.app, first));
    b.app.add_station();
    b.app.station_tabs_settled();
    let other = (0..b.app.bench_count()).find(|&i| i != first).unwrap();
    let r = b.app.bench.test.plan_run.as_ref().unwrap();
    let (run, dir) = (r.run.clone(), r.watch_dir().to_path_buf());
    let path = store::run_path(&dir, run.id()).unwrap();
    let mut second = Running::new(run, path, dir, "Other".into());
    second.pause.sheet = true;
    b.app
        .with_bench(other, |a| a.bench.test.plan_run = Some(second));
    b.app.show_bench(other);
    frame(&mut b, &ctx, Vec::new(), true);
    assert!(up(&b.app, first) && !up(&b.app, other));
    frame(&mut b, &ctx, key(egui::Key::Escape), true);
    assert!(!up(&b.app, first) && up(&b.app, other), "then the other's");
}
