//! The servo stand's model, once: its parts, its pose, its cables and the
//! rasteriser that draws them (#3135, spec rev 2, Hugh 177; math rules
//! Norm 200). The app draws the stand from this crate, and the model page
//! and the blog are this crate built for wasm, so all three show the same
//! pixels for the same state, view and size.
//!
//! The crate takes a held state and returns a picture. Core holds the
//! state; the one thing the crate decides is where the stand may stop
//! ([`range::in_operating_range`], from the sweep's stop states), so the
//! confirm check, the planner and park share it.
//!
//! **Same bits everywhere** (Norm 200, Q4): no dependency but the pinned
//! `libm`; no platform maths (the crate's `clippy.toml` refuses it); no
//! hash-map iteration; no SIMD; a NaN is a failure, never a value.
//!
//! **Sign-off** (spec section 6): `APPROVED.toml` holds a hash of the
//! model's sources. A change to them fails the `approved` test until that
//! file is updated in the same PR, where a gate sees it.

#![deny(unsafe_code)]
#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

#[cfg(not(target_arch = "wasm32"))]
pub mod approved;
pub mod cables;
pub mod checks;
pub mod contact;
mod deepest;
pub mod dims;
mod friction;
mod frozen;
pub mod geom;
pub mod golden;
pub mod ink;
mod integral;
mod pair;
pub mod parts;
pub mod pose;
pub mod range;
pub mod raster;
pub mod rest;
pub mod sha256;
pub mod topology;
#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code, reason = "the page calls the exported functions by name")]
mod wasm;

pub use cables::Obstacles;
pub use cables::{Solved, Solver, Tenths, Which};
pub use checks::Report;
pub use parts::Model;
pub use pose::State;
pub use raster::{Ground, Painted, View};

/// What the eye looks at: the head, from the rotation servo's horn to the
/// clamp (the approved page's aim).
pub fn head() -> geom::V3 {
    [-18.0, -55.0, dims::h() - 32.0]
}

/// The approved page's distance and zoom.
const DIST_MM: f64 = 560.0;
const ZOOM: f64 = 1.55;

impl View {
    /// The confirm step's start view: from behind, on the user's right, so
    /// the tilt cable, the microphone cable and their wraps show (spec
    /// section 4; from the front they hide behind the silver tube).
    pub fn from_behind() -> View {
        View {
            yaw_deg: 140.0,
            pitch_deg: 25.0,
            zoom: ZOOM,
            dist_mm: DIST_MM,
            target: head(),
        }
    }

    /// From the front: the dial, the I mark and the pad.
    pub fn from_the_front() -> View {
        View {
            yaw_deg: 30.0,
            pitch_deg: 16.0,
            ..View::from_behind()
        }
    }
}

/// The parts at `s`, in world mm, with their colours.
pub fn posed_parts(model: &Model, s: &State) -> Vec<Painted> {
    let mut out = Vec::with_capacity(model.triangles());
    for part in &model.parts {
        for t in &part.tris {
            out.push((t.p.map(|p| pose::world(p, part.moves, s)), t.ink));
        }
    }
    out
}

/// The cables' skins, coloured: a cable the model can't show at this
/// state (its plug or its depth over the limit in `report`) is amber, as
/// on the frozen page, and so is the tilt cable at full reach
/// ([`Report::cable_amber`]).
pub fn posed_cables(cables: &Solved, report: &Report) -> Vec<Painted> {
    let mut out = Vec::new();
    for (which, rope) in &cables.ropes.0 {
        let ink = which.ink(report.cable_amber(*which));
        out.extend(rope.mesh().into_iter().map(|p| (p, ink)));
    }
    out
}

/// The stand's model with its cable solver: build once, then draw states.
#[derive(Clone, Debug)]
pub struct Scene {
    pub model: Model,
    pub solver: Solver,
    /// The last held state drawn, its checks and its posed triangles: a
    /// view or size change at the same held state only rasterises again,
    /// and never re-solves or re-checks (#3183 item 3).
    posed: Option<(Tenths, Report, Vec<Painted>)>,
}

/// A drawn state: its pixels (RGBA, row by row) and the cables' checks.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub report: Report,
}

impl Default for Scene {
    fn default() -> Self {
        Scene::new()
    }
}

impl Scene {
    pub fn new() -> Scene {
        Scene {
            model: Model::reference(),
            solver: Solver::new(),
            posed: None,
        }
    }

    /// The held state `s` drawn from `view` at `width` × `height` pixels,
    /// or `None` for a state with an angle that is not a number. The
    /// picture is of `s` rounded to 0.1°, the state the cables are solved
    /// for.
    pub fn draw(
        &mut self,
        s: &State,
        view: &View,
        width: usize,
        height: usize,
        ground: &Ground,
    ) -> Option<Picture> {
        let at = Tenths::of(s)?;
        if self.posed.as_ref().is_none_or(|(was, _, _)| *was != at) {
            let solved = self.solver.at(s)?.clone();
            let held = solved.at.state();
            let report = checks::check(&self.model, &solved);
            let mut tris = posed_parts(&self.model, &held);
            tris.extend(posed_cables(&solved, &report));
            self.posed = Some((at, report, tris));
        }
        let (_, report, tris) = self.posed.as_ref()?;
        let report = report.clone();
        let rgba = raster::draw(tris, view, width, height, ground);
        Some(Picture {
            width: width.max(2),
            height: height.max(2),
            rgba,
            report,
        })
    }
}

/// The f64 bits of every cable point of `cables`, in order, little-endian:
/// what the golden hashes are taken over.
pub fn cable_bits(cables: &Solved) -> Vec<u8> {
    let mut out = Vec::new();
    for (_, rope) in &cables.ropes.0 {
        for p in &rope.shape.p {
            for v in p {
                out.extend_from_slice(&v.to_bits().to_le_bytes());
            }
        }
        // The friction grips the next path step starts from are solver
        // state too (Norm 200 on #3144, 7651429598), so they are hashed.
        for g in &rope.grips {
            out.extend_from_slice(&(g.piece as u64).to_le_bytes());
            let held = match g.held {
                friction::Held::Part(m) => [
                    0,
                    u64::from(m.level),
                    u64::from(m.lower) * 2 + u64::from(m.cradled),
                ],
                friction::Held::Cable { cable, piece } => [1, cable as u64, piece as u64],
            };
            for v in held {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for v in [g.t, g.u, g.load, g.w]
                .iter()
                .chain(&g.anchor)
                .chain(&g.normal)
            {
                out.extend_from_slice(&v.to_bits().to_le_bytes());
            }
        }
        for ((piece, thing, k), a) in &rope.marks {
            for v in [*piece, thing[0], thing[1], thing[2], *k] {
                out.extend_from_slice(&(v as u64).to_le_bytes());
            }
            for v in a {
                out.extend_from_slice(&v.to_bits().to_le_bytes());
            }
        }
    }
    out
}

/// The 187 states of the model's sweep (the approved page's sweep.js):
/// rotation −360° to +360° in 10° steps at tilt 0, then tilt −90° to +90°
/// in 10° steps at rotations −340°, −180°, 0°, 90°, 180° and 340°.
pub fn sweep_states() -> Vec<State> {
    let mut out = Vec::new();
    for r in (-360..=360).step_by(10) {
        out.push(State::servos(f64::from(r), 0.0));
    }
    for r in [-340, -180, 0, 90, 180, 340] {
        for t in (-90..=90).step_by(10) {
            out.push(State::servos(f64::from(r), f64::from(t)));
        }
    }
    out
}

/// The twelve fixed states whose pictures are hashed (spec test 1): 6
/// down, 3 down, 9 down, dial up both ways, rotation ±340°, and the
/// manual joints not set three ways.
pub fn picture_states() -> Vec<State> {
    let j = |tube: f64, cradle: f64| State {
        tube_joint_deg: tube,
        cradle_joint_deg: cradle,
        ..State::SIX_DOWN
    };
    vec![
        State::SIX_DOWN,
        State::servos(90.0, 0.0),
        State::servos(-90.0, 0.0),
        State::servos(90.0, 90.0),
        State::servos(-90.0, -90.0),
        State::servos(340.0, 0.0),
        State::servos(-340.0, 0.0),
        j(90.0, 0.0),
        j(0.0, 30.0),
        j(90.0, 30.0),
        State::servos(180.0, 0.0),
        State::servos(90.0, -90.0),
    ]
}

/// The ground the golden pictures are drawn on: the frozen page's neutral
/// light grey and its desk.
pub const GOLDEN_GROUND: Ground = Ground {
    bg: [236, 236, 233],
    desk: ink::MAT,
};
