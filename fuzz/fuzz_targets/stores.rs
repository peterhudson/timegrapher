//! The files the settings folder and a take keep: test plans and a plan under
//! way, a poise trial, own calibres, clock corrections, a watch's details and
//! the beats kept beside a take. The first byte picks the reader.
#![no_main]
use libfuzzer_sys::fuzz_target;
use timegrapher_core::plan::{self, store, words};
use timegrapher_core::*;
#[path = "common.rs"]
mod common;

/// The time a plan is read at, Unix seconds.
const NOW: f64 = 1.79e9;
/// Stops in the Positions Test's list.
const STOPS: usize = 6;
fuzz_target!(|d: &[u8]| {
    let Some((k, r)) = d.split_first() else {
        return;
    };
    let dir = common::scratch("stores");
    let p = dir.join("s.json");
    std::fs::write(&p, r).unwrap();
    match k % 7 {
        0 => {
            if let Ok((_, s)) = store::PlanStore::update_at(&p, |_| Ok(())) {
                store::PlanStore::load_from(&p).expect("a store just written reads");
                for pl in &s.plans {
                    plan_words(pl);
                }
            }
        }
        1 => {
            if let Ok(mut run) = store::load_run(&p) {
                plan_words(&run.plan);
                let _ = (
                    plan::next(&run, NOW, &[]),
                    plan::interrupted(&run, &[], NOW),
                );
                for i in 0..run.steps.len() {
                    let _ = plan::row_state(&run, i, NOW, STOPS).map(words::row_state);
                    let _ = (
                        run.positions(i),
                        run.hold_whole(i),
                        run.link(i),
                        words::status_bar(&run, "w", i),
                    );
                }
                let _ = (
                    words::running_title(&run, "w"),
                    words::group_tags(&run, true, NOW),
                    run.watch_stopped(),
                );
                let _ = words::group_hover(&run, NOW, Default::default(), STOPS);
                let _ = plan::run_down::read_steps(&run.plan, &run);
            }
        }
        2 => {
            std::fs::write(dir.join(poise_balance::TRIAL_FILE), r).unwrap();
            if let Ok(Some(t)) = poise_balance::KeptTrial::read(&dir) {
                let b = &t.balance;
                let _ = (
                    b.numbers(),
                    b.screws_named(),
                    b.poising_named(),
                    b.heavy_screws(t.place_deg),
                    b.poising(),
                );
            }
        }
        3 => {
            if let Ok(u) = calibre_store::UserCalibres::load(&p) {
                let c = calibre_store::Catalog::new(&u);
                for e in c.search("").into_iter().filter(|e| e.is_custom()).take(8) {
                    let _ = (
                        c.slots(e),
                        c.train(e),
                        c.train_input(e),
                        c.wheels(e),
                        c.meshes(e),
                    );
                    let _ = (c.contribution(e, "1"), c.contribution_url(e, "1"));
                }
            }
        }
        4 => {
            if let Ok(s) = clockstore::ClockStore::load_from(&p) {
                s.save_to(&p).unwrap();
                clockstore::ClockStore::load_from(&p).expect("a store just written reads");
            }
        }
        5 => {
            std::fs::write(dir.join(library::WATCH_FILE), r).unwrap();
            let _ = library::Watch::read(&dir);
        }
        _ => {
            if let Some((log, peak)) = beat_cache::decode(r) {
                assert!(beat_cache::decode(&beat_cache::encode(&log, peak)).is_some());
            }
        }
    }
});

/// Every line the panes say of a plan.
fn plan_words(pl: &plan::Plan) {
    let _ = (words::plan_caption(pl), words::plan_title(pl));
    for (i, s) in pl.steps.iter().enumerate() {
        let _ = (
            words::settings_line(s, Default::default()),
            words::holds_line(pl, i, STOPS),
        );
        let _ = (
            plan::row_before_start(pl, i, STOPS),
            plan::set_before_h(pl, i, STOPS),
            plan::needs_full_wind_before(pl, i),
        );
    }
}
