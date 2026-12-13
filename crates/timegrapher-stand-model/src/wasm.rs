//! The model page's door into the crate: plain exported functions over a
//! shared pixel buffer, no bindings crate. The page calls [`draw`], then
//! reads `width × height × 4` bytes from [`pixels`] into its canvas.

use std::sync::Mutex;

use crate::{Ground, Scene, State, View};

struct Page {
    scene: Scene,
    rgba: Vec<u8>,
    can_show: bool,
    hash: String,
}

static PAGE: Mutex<Option<Page>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Page) -> T) -> T {
    let mut g = PAGE.lock().unwrap_or_else(|e| e.into_inner());
    let page = g.get_or_insert_with(|| Page {
        scene: Scene::new(),
        rgba: Vec::new(),
        can_show: false,
        hash: String::new(),
    });
    f(page)
}

/// Draw the held state from the view into the shared buffer. Returns 1
/// when the model can show the state, 2 when it can but the tilt cable is
/// at full reach ([`crate::checks::FULL_REACH_NOTE`]: no check offered),
/// 0 when it can't, −1 for a state with an angle that is not a number.
#[unsafe(no_mangle)]
#[expect(
    clippy::too_many_arguments,
    reason = "plain numbers across the wasm boundary"
)]
pub extern "C" fn draw(
    rotation: f64,
    tilt: f64,
    tube_joint: f64,
    cradle_joint: f64,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    width: u32,
    height: u32,
    bg: u32,
    desk: u32,
) -> i32 {
    let s = State {
        rotation_deg: rotation,
        tilt_deg: tilt,
        tube_joint_deg: tube_joint,
        cradle_joint_deg: cradle_joint,
    };
    let view = View {
        yaw_deg: yaw,
        pitch_deg: pitch,
        zoom,
        ..View::from_behind()
    };
    let byte = |c: u32, k: u32| ((c >> (8 * k)) & 255) as u8;
    let ground = Ground {
        bg: [byte(bg, 2), byte(bg, 1), byte(bg, 0)],
        desk: [2, 1, 0].map(|k| f64::from(byte(desk, k)) / 255.0),
    };
    with(|p| {
        match p
            .scene
            .draw(&s, &view, width as usize, height as usize, &ground)
        {
            Some(pic) => {
                p.can_show = pic.report.can_show();
                p.rgba = pic.rgba;
                // 2: shown, but the tilt cable is at full reach.
                if p.can_show && pic.report.full_reach {
                    2
                } else {
                    i32::from(p.can_show)
                }
            }
            None => {
                p.rgba.clear();
                -1
            }
        }
    })
}

/// Where the last drawing's bytes start in the module's memory.
#[unsafe(no_mangle)]
pub extern "C" fn pixels() -> *const u8 {
    with(|p| p.rgba.as_ptr())
}

/// How many bytes the last drawing has.
#[unsafe(no_mangle)]
pub extern "C" fn pixels_len() -> u32 {
    with(|p| p.rgba.len() as u32)
}

/// The golden hashes, worked out in wasm for the CI check: which = 0
/// hashes the f64 bits of every cable point over the 187-state sweep;
/// 1 to 12 hash the RGBA of picture state which − 1 from behind, 13 to 24
/// from the front, at 320 × 240 on the golden ground. Returns the hex
/// digest's length; [`hash`] has its bytes.
#[unsafe(no_mangle)]
pub extern "C" fn golden(which: u32) -> u32 {
    let h = crate::golden::hash(which as usize).unwrap_or_default();
    with(|p| {
        p.hash = h;
        p.hash.len() as u32
    })
}

/// Where the last golden hash's hex bytes start.
#[unsafe(no_mangle)]
pub extern "C" fn hash() -> *const u8 {
    with(|p| p.hash.as_ptr())
}
