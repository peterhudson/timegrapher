//! The parts' colours, 0 to 1, as the frozen model page has them (the
//! palette the owner asked for on 11 Dec: each part and each cable its
//! own colour, on a neutral light grey).

pub type Rgb = [f64; 3];

pub const BASE: Rgb = [0.45, 0.46, 0.48];
pub const RISER: Rgb = [0.45, 0.46, 0.48];
pub const ROTATION_SERVO: Rgb = [0.13, 0.2, 0.48];
pub const TILT_SERVO: Rgb = [0.13, 0.2, 0.48];
pub const PAD: Rgb = [0.9, 0.4, 0.65];
pub const CONTROLLER_CABLE: Rgb = [0.2, 0.5, 0.95];
pub const TILT_CABLE: Rgb = [0.3, 0.72, 0.25];
pub const MIC_CABLE: Rgb = [0.6, 0.3, 0.8];
pub const BRACKET: Rgb = [0.72, 0.73, 0.75];
pub const ALUMINIUM: Rgb = [0.74, 0.75, 0.77];
pub const HORN: Rgb = [0.70, 0.71, 0.74];
pub const BRASS: Rgb = [0.79, 0.62, 0.27];
pub const CRADLE: Rgb = [0.1, 0.55, 0.55];
pub const PICKUP: Rgb = [0.55, 0.56, 0.59];
pub const CLAMP: Rgb = [0.07, 0.07, 0.08];
pub const STEEL: Rgb = [0.83, 0.84, 0.86];
pub const CROWN: Rgb = [0.93, 0.94, 0.96];
pub const DIAL: Rgb = [0.2, 0.22, 0.25];
pub const HAND: Rgb = [0.95, 0.95, 0.95];
/// The desk under the stand on the page.
pub const MAT: Rgb = [0.84, 0.84, 0.82];
/// A cable the model can't show at this state: its far end more than
/// 0.5 mm off its plug, or its surface more than 0.3 mm in something.
pub const TAUT: Rgb = [0.95, 0.55, 0.1];
pub const CASE: Rgb = [0.35, 0.3, 0.25];
pub const LABEL: Rgb = [0.85, 0.62, 0.12];
/// The I mark across the tube's seam.
pub const MARK: Rgb = [0.05, 0.05, 0.06];
