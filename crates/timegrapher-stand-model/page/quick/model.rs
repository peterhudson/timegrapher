//! Rigid viewer with a single static reference at 6 down. Only the
//! following geometry and drawing modules are built into this binary.
#![allow(dead_code)]
#[path = "../../src/dims.rs"]
mod dims;
#[path = "../../src/geom.rs"]
mod geom;
#[path = "../../src/ink.rs"]
mod ink;
#[path = "../../src/parts.rs"]
mod parts;
#[path = "../../src/pose.rs"]
mod pose;
#[path = "../../src/raster.rs"]
mod raster;
use geom::*;
use parts::Model;
use pose::State;
use raster::{Ground, Painted, View};
use std::sync::{Mutex, OnceLock};

// A visual landmark at the reference pose only. The two connectors
// are fixed by the part drawings. The arc between them is illustrative.
const N: usize = 36;
type Line = [V3; N];

fn stroke(tris: &mut Vec<Painted>, points: [V3; 4], colour: ink::Rgb, radius: f64) {
    let [a, b, c, d] = points;
    let p: Line = std::array::from_fn(|i| {
        let t = i as f64 / (N - 1) as f64;
        let u = 1.0 - t;
        add(
            add(mul(a, u * u * u), mul(b, 3. * u * u * t)),
            add(mul(c, 3. * u * t * t), mul(d, t * t * t)),
        )
    });
    let mut up = [1., 0., 0.];
    let mut last = None::<[V3; 8]>;
    for i in 0..N {
        let dir = unit(sub(p[(i + 1).min(N - 1)], p[i.saturating_sub(1)]));
        if dot(dir, up).abs() > 0.999 {
            up = if dir[2].abs() < 0.9 {
                [0., 0., 1.]
            } else {
                [0., 1., 0.]
            };
        }
        let right = unit(cross(dir, up));
        up = unit(cross(right, dir));
        let ring = std::array::from_fn(|j| {
            let angle = TAU * j as f64 / 8.;
            add(
                p[i],
                add(
                    mul(right, radius * cos(angle)),
                    mul(up, radius * sin(angle)),
                ),
            )
        });
        if let Some(prev) = last {
            for j in 0..8 {
                let k = (j + 1) % 8;
                tris.push(([prev[j], prev[k], ring[j]], colour));
                tris.push(([ring[j], prev[k], ring[k]], colour));
            }
        }
        last = Some(ring);
    }
}

fn scene(at: &State, leads: i32) -> Vec<Painted> {
    static PARTS: OnceLock<Model> = OnceLock::new();
    let model = PARTS.get_or_init(Model::reference);
    let mut tris = Vec::with_capacity(model.triangles());
    for part in &model.parts {
        for t in &part.tris {
            tris.push((t.p.map(|p| pose::world(p, part.moves, at)), t.ink));
        }
    }
    if leads > 0 && *at == State::SIX_DOWN {
        let (r, h) = (dims::r() + 21.23, dims::h());
        let fixed = |v| pose::place(flip(v), 0, at);
        if leads == 2 {
            // Controller and mic are secondary cues, shown only in this view.
            stroke(
                &mut tris,
                [
                    fixed([8., -17.3, 22.]),
                    [10., 40., 66.],
                    [9., 37., r],
                    fixed([5., -16., r]),
                ],
                [0.23, 0.47, 0.69],
                1.65,
            );
            stroke(
                &mut tris,
                [
                    pose::place(flip([33., dims::TUBE_Y, h]), 2, at),
                    [0., -dims::TUBE_Y, h + 94.],
                    [84., 71., h + 45.],
                    [60., 120., 2.5],
                ],
                [0.43, 0.38, 0.54],
                1.55,
            );
        }
        // Rotation servo to tilt servo. High contrast, both ends visible
        // from the reference view. No cable state exists at any other pose.
        stroke(
            &mut tris,
            [
                fixed([-5., -16., r]),
                [-11., 42., h + 51.],
                [-10., -45.5, h + 57.],
                pose::place(flip([16., 45.5, h + 5.]), 1, at),
            ],
            [1., 0.46, 0.03],
            2.75,
        );
    }
    tris
}

struct Drawing {
    at: State,
    leads: i32,
    tris: Vec<Painted>,
    pixels: Vec<u8>,
}
static LAST: Mutex<Option<Drawing>> = Mutex::new(None);

#[unsafe(no_mangle)]
pub extern "C" fn quick(
    r: f64,
    t: f64,
    tube: f64,
    cradle: f64,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    w: usize,
    h: usize,
    leads: i32,
) -> *const u8 {
    if !(2..=4096).contains(&w)
        || !(2..=4096).contains(&h)
        || ![r, t, tube, cradle, yaw, pitch, zoom]
            .iter()
            .all(|x| x.is_finite())
        || r.abs() > 200.
        || t.abs() > 100.
    {
        return std::ptr::null();
    }
    let at = State {
        rotation_deg: r,
        tilt_deg: t,
        tube_joint_deg: tube,
        cradle_joint_deg: cradle,
    };

    let mut store = LAST.lock().unwrap();
    if store
        .as_ref()
        .is_none_or(|p| p.at != at || p.leads != leads)
    {
        *store = Some(Drawing {
            at,
            leads,
            tris: scene(&at, leads),
            pixels: vec![],
        });
    }
    let d = store.as_mut().unwrap();
    let view = View {
        yaw_deg: yaw,
        pitch_deg: pitch,
        zoom,
        dist_mm: 560.,
        target: [-12., -40., dims::h() - 27.],
    };
    let ground = Ground {
        bg: [236, 236, 233],
        desk: [214., 214., 209.].map(|v| v / 255.),
    };
    d.pixels = raster::draw(&d.tris, &view, w, h, &ground);
    d.pixels.as_ptr()
}
