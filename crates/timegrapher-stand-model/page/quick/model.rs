//! Interactive viewer only. The detailed solver, the range lookup,
//! rigid geometry and rasteriser come from the unmodified model crate.
//! Never use the coloured guide lines to judge clearances or authorise a move.
use model::{cables, geom::*, range, Ground, Model, Painted, State, View, Which};
use std::sync::{Mutex, OnceLock};
use timegrapher_stand_model as model;

const N: usize = cables::POINTS;
const LAID: &[u8] = include_bytes!(env!("STAND_SEED"));
type Line = [V3; N];

fn initial(k: usize) -> Line {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let a = ((k * N + i) * 3 + j) * 4;
            f32::from_le_bytes(LAID[a..a + 4].try_into().unwrap()) as f64
        })
    })
}

// The three leads start on the paths sampled at 6 down. Reposition
// their plugs on the same rotation-then-tilt path as the reference model.
// Distance constraints and the original obstacle shapes guide the curves.
// No contact forces, grip history, cable-cable contact or tautness verdict.
fn guide(which: Which, points: &mut Line, s: &State) {
    let ob = cables::obstacles(s);
    let (a, b) = which.ends(&cables::ends(s));
    let length = which.make().length / (N - 1) as f64;
    let delta_a = sub(a.at, points[0]);
    let delta_b = sub(b.at, points[N - 1]);
    for (i, v) in points.iter_mut().enumerate() {
        let u = i as f64 / (N - 1) as f64;
        *v = add(
            *v,
            add(mul(delta_a, (1. - u).powi(3)), mul(delta_b, u.powi(3))),
        );
    }
    points[0] = a.at;
    points[1] = add(a.at, mul(unit(a.out), length));
    points[N - 2] = add(b.at, mul(unit(b.out), length));
    points[N - 1] = b.at;
    for _ in 0..5 {
        for i in 1..N - 2 {
            let d = sub(points[i + 1], points[i]);
            let v = mul(d, 0.5 * (1. - length / len(d).max(0.001)));
            if i > 1 {
                points[i] = add(points[i], v);
            }
            if i < N - 3 {
                points[i + 1] = sub(points[i + 1], v);
            }
        }
        for i in 2..N - 2 {
            let avg = mul(add(points[i - 1], points[i + 1]), 0.5);
            points[i] = add(mul(points[i], 0.75), mul(avg, 0.25));
            cables::collide(&mut points[i], which.make().thick / 2., &ob);
        }
    }
}

fn tube(tris: &mut Vec<Painted>, p: &Line, which: Which) {
    let colour = which.ink(false);
    let radius = which.make().width * 0.41;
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

fn scene(at: &State, leads: bool) -> Vec<Painted> {
    static PARTS: OnceLock<Model> = OnceLock::new();
    let mut tris = model::posed_parts(PARTS.get_or_init(Model::reference), at);
    if leads {
        for (k, which) in Which::ALL.iter().copied().enumerate() {
            let mut line = initial(k);
            if k != 0 {
                for tilt in [false, true] {
                    if tilt && which == Which::Tilt {
                        continue;
                    }
                    let angle = if tilt { at.tilt_deg } else { at.rotation_deg };
                    let steps = (angle.abs() / 12.).ceil() as usize;
                    for i in 1..=steps {
                        let v = angle * i as f64 / steps as f64;
                        let s = if tilt {
                            State::servos(at.rotation_deg, v)
                        } else {
                            State::servos(v, 0.)
                        };
                        guide(which, &mut line, &s);
                    }
                }
            }
            tube(&mut tris, &line, which);
        }
    }
    tris
}

struct Drawing {
    at: State,
    leads: bool,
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
        || r.abs() > 720.
        || t.abs() > 180.
    {
        return std::ptr::null();
    }
    let at = State {
        rotation_deg: r,
        tilt_deg: t,
        tube_joint_deg: tube,
        cradle_joint_deg: cradle,
    };
    let leads = leads != 0;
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
        ..View::from_behind()
    };
    let ground = Ground {
        bg: [236, 236, 233],
        desk: [214., 214., 209.].map(|v| v / 255.),
    };
    d.pixels = model::raster::draw(&d.tris, &view, w, h, &ground);
    d.pixels.as_ptr()
}

// Use the crate's real table for this distinction, never the guide lines.
#[unsafe(no_mangle)]
pub extern "C" fn lookup(r: f64, t: f64, tube: f64, cradle: f64) -> i32 {
    let s = State {
        rotation_deg: r,
        tilt_deg: t,
        tube_joint_deg: tube,
        cradle_joint_deg: cradle,
    };
    if !s.joints_set() {
        return -1;
    }
    if range::in_operating_range(&s) {
        return 2;
    }
    if range::passable(&s) {
        return 1;
    }
    0
}
