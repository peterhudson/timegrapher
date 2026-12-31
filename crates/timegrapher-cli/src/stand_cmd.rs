//! `timegrapher stand`: a motorised stand's controller and servos (#3030).
//! Core's `stand::bench` does the work and words each report; this prints
//! it as text or as a `timegrapher.stand/2` document.

use crate::output;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use timegrapher_core::stand::bench::{self, Bench, Target};

pub enum Action {
    List,
    Read {
        ids: Vec<u8>,
        all_ids: bool,
        /// Read again every so many ms for so many seconds (`--every`,
        /// `--for`): a log, one line per read.
        log: Option<(u32, f64)>,
    },
    Jog {
        id: u8,
        deg: f64,
    },
    Move {
        position: Option<String>,
        tilt: Option<f64>,
        rotation: Option<f64>,
        id: Option<u8>,
    },
    Release {
        ids: Vec<u8>,
        all_ids: bool,
    },
    SetBusId {
        id: u8,
        to: u8,
    },
    Wiggle {
        id: Option<u8>,
        times: u32,
    },
}

/// The action's name in the JSON document.
fn name(a: &Action) -> &'static str {
    match a {
        Action::List => "list",
        Action::Read { .. } => "read",
        Action::Jog { .. } => "jog",
        Action::Move { .. } => "move",
        Action::Release { .. } => "release",
        Action::SetBusId { .. } => "set-bus-id",
        Action::Wiggle { .. } => "wiggle",
    }
}

fn show<T: Serialize + std::fmt::Display>(
    action: &str,
    controller: Option<&str>,
    report: &T,
    json: bool,
) -> Result<(), String> {
    if !json {
        println!("{report}");
        return Ok(());
    }
    output::print(
        "stand",
        json!({ "controller": controller }),
        &body(action, report)?,
    )
}

/// `report` as the body of a `timegrapher.stand/1` document: its fields
/// and the action's name.
fn body<T: Serialize>(action: &str, report: &T) -> Result<Value, String> {
    let mut body = serde_json::to_value(report).map_err(|e| e.to_string())?;
    if let Value::Object(m) = &mut body {
        m.insert("action".into(), json!(action));
    }
    Ok(body)
}

pub fn run(a: Action, controller: Option<&str>, json: bool) -> Result<(), String> {
    let action = name(&a);
    if let Action::List = a {
        return show(action, None, &bench::list()?, json);
    }
    let mut b = match a {
        // By a bare bus ID, which another, new stand may have too.
        Action::Jog { .. } | Action::SetBusId { .. } | Action::Wiggle { id: Some(_), .. } => {
            Bench::open(controller)?
        }
        _ => Bench::open_kept(controller)?,
    };
    match a {
        Action::List => unreachable!("listed above"),
        Action::Read {
            ids,
            all_ids,
            log: None,
        } => show(action, controller, &b.read(&ids, all_ids)?, json),
        Action::Read {
            ids,
            all_ids,
            log: Some((every_ms, for_s)),
        } => read_log(&mut b, controller, &ids, all_ids, every_ms, for_s, json),
        Action::Jog { id, deg } => show(action, controller, &b.jog(id, deg)?, json),
        Action::Move {
            position,
            tilt,
            rotation,
            id,
        } => {
            let target = match &position {
                Some(p) => Target::Position(p),
                None => Target::Angles {
                    tilt_deg: tilt,
                    rotation_deg: rotation,
                },
            };
            show(action, controller, &b.move_set_up(target, id)?, json)
        }
        Action::Release { ids, all_ids } => {
            show(action, controller, &b.release(&ids, all_ids)?, json)
        }
        Action::SetBusId { id, to } => show(action, controller, &b.set_bus_id(id, to)?, json),
        Action::Wiggle { id, times } => show(action, controller, &b.wiggle(id, times)?, json),
    }
}

/// `stand read --every MS --for S`: read the same servos again and again,
/// on a fixed schedule from the first read, and print each read as it
/// comes: with `--json` one `timegrapher.stand/2` document per line, each
/// with `elapsed_ms`, the time since the first read began; as text each
/// read under its time. A read that falls behind its slot is made at once
/// and the next slot still keeps the schedule, so `elapsed_ms` shows any
/// hold-up. The servos are those the first read found: later reads ask
/// only them, so no time goes on IDs that never answer.
fn read_log(
    b: &mut Bench,
    controller: Option<&str>,
    ids: &[u8],
    all_ids: bool,
    every_ms: u32,
    for_s: f64,
    json: bool,
) -> Result<(), String> {
    let mut start: Option<Instant> = None;
    let every = Duration::from_millis(u64::from(every_ms));
    let span = Duration::from_secs_f64(for_s);
    let mut ids = ids.to_vec();
    let mut all_ids = all_ids;
    let mut slot = Duration::ZERO;
    while slot <= span {
        if let Some(wait) = start.and_then(|s| slot.checked_sub(s.elapsed())) {
            std::thread::sleep(wait);
        }
        let now = Instant::now();
        let elapsed = now - *start.get_or_insert(now);
        let report = b.read(&ids, all_ids)?;
        let mut doc = body("read", &report)?;
        if ids.is_empty() {
            ids = doc["servos"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s["bus_id"].as_u64().and_then(|i| u8::try_from(i).ok()))
                .collect();
            all_ids = false;
        }
        let ms = (elapsed.as_secs_f64() * 1000.0).round() as u64;
        if json {
            doc["elapsed_ms"] = json!(ms);
            output::print_line("stand", json!({ "controller": controller }), &doc)?;
        } else {
            println!("+{:.3} s\n{report}", elapsed.as_secs_f64());
        }
        slot += every;
    }
    Ok(())
}
