//! `timegrapher stand`: a motorised stand's controller and servos (#3030).
//! Core's `stand::bench` does the work and words each report; this prints
//! it as text or as a `timegrapher.stand/1` document.

use crate::output;
use serde::Serialize;
use serde_json::{json, Value};
use timegrapher_core::stand::bench::{self, Bench, Target, WindConfirm};

pub enum Action {
    List,
    Read {
        ids: Vec<u8>,
        all_ids: bool,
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
    Wind {
        how: WindConfirm,
        id: Option<u8>,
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
        Action::Wind { .. } => "wind",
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
    let mut body = serde_json::to_value(report).map_err(|e| e.to_string())?;
    if let Value::Object(m) = &mut body {
        m.insert("action".into(), json!(action));
    }
    output::print("stand", json!({ "controller": controller }), &body)
}

pub fn run(a: Action, controller: Option<&str>, json: bool) -> Result<(), String> {
    let action = name(&a);
    if let Action::List = a {
        return show(action, None, &bench::list()?, json);
    }
    let mut b = Bench::open(controller)?;
    match a {
        Action::List => unreachable!("listed above"),
        Action::Read { ids, all_ids } => show(action, controller, &b.read(&ids, all_ids)?, json),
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
            let moved = b.move_to(target, id);
            if let (Err(why), true, Some((code, nearest))) = (&moved, json, b.range_refusal()) {
                // Refused by the operating range (#3183): its key, and the
                // nearest stop in range when there is one.
                let mut body = json!({ "action": action, "refused": code, "error": why });
                if let (Value::Object(m), Some((r, t))) = (&mut body, nearest) {
                    m.insert(
                        "nearest".into(),
                        json!({ "rotation_deg": r, "tilt_deg": t }),
                    );
                }
                output::print("stand", json!({ "controller": controller }), &body)?;
            }
            show(action, controller, &moved?, json)
        }
        Action::Release { ids, all_ids } => {
            show(action, controller, &b.release(&ids, all_ids)?, json)
        }
        Action::SetBusId { id, to } => show(action, controller, &b.set_bus_id(id, to)?, json),
        Action::Wiggle { id, times } => show(action, controller, &b.wiggle(id, times)?, json),
        Action::Wind { how, id } => show(action, controller, &b.winds(how, id)?, json),
    }
}
