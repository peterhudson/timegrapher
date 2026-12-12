//! Vectors, and the only trigonometry the model uses.
//!
//! Every function that isn't exact in IEEE f64 goes through the pinned
//! `libm` crate, so the same source gives the same bits on every computer
//! and in the wasm build (Norm 200, #3135, Q4). `+ − × ÷`, `sqrt`, `abs`,
//! `floor`, `ceil`, `min`, `max` and `clamp` are exact and are used as
//! they are; `mul_add` never is. The crate's `clippy.toml` refuses the
//! platform's `sin`, `cos`, `tan`, `atan2`, `hypot`, `powi`, `powf` and
//! `exp`.

/// A point or a direction, millimetres.
pub type V3 = [f64; 3];

pub const PI: f64 = core::f64::consts::PI;
pub const TAU: f64 = core::f64::consts::TAU;
/// Degrees to radians, as the reference page writes it (`Math.PI/180`).
pub const D2R: f64 = PI / 180.0;

pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}

pub fn acos(x: f64) -> f64 {
    libm::acos(x)
}

pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

/// Round to the nearest whole number, ties to even (what a browser does
/// writing a number into an image's bytes).
pub fn rint(x: f64) -> f64 {
    libm::rint(x)
}

/// Round to the nearest whole number, ties away from zero.
pub fn round(x: f64) -> f64 {
    libm::round(x)
}

/// The length of a vector of any size, worked out as a browser's
/// `Math.hypot` does (V8: each value over the largest, squares summed with
/// Kahan's compensation, the root times the largest), so the crate's
/// lengths are the reference page's to the bit. Exact operations only.
pub fn hypot(v: &[f64]) -> f64 {
    let mut max = 0.0_f64;
    for x in v {
        if x.is_nan() {
            return f64::NAN;
        }
        max = max.max(x.abs());
    }
    if max == f64::INFINITY {
        return max;
    }
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0_f64, 0.0_f64);
    for x in v {
        let n = x.abs() / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// The length of (x, y), as `Math.hypot(x, y)` reads it.
pub fn hypot2(x: f64, y: f64) -> f64 {
    hypot(&[x, y])
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The length of `a`, as `Math.hypot(...a)` reads it.
pub fn len(a: V3) -> f64 {
    hypot(&a)
}

/// `a` made one long; a zero vector is left as it is.
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        a
    }
}

/// `v` turned by `th` radians about the unit axis `u` (Rodrigues).
pub fn turn(v: V3, u: V3, th: f64) -> V3 {
    let (c, s) = (cos(th), sin(th));
    let k = dot(u, v);
    let x = cross(u, v);
    [
        v[0] * c + x[0] * s + u[0] * k * (1.0 - c),
        v[1] * c + x[1] * s + u[1] * k * (1.0 - c),
        v[2] * c + x[2] * s + u[2] * k * (1.0 - c),
    ]
}

/// A point written with Y toward the user, in the model's frame (+Y away).
pub fn flip(p: V3) -> V3 {
    [p[0], -p[1], p[2]]
}

/// The shortest distance between the pieces `p0`–`p1` and `q0`–`q1`, and
/// the closest point on each.
pub fn segment_segment(p0: V3, p1: V3, q0: V3, q1: V3) -> (f64, V3, V3) {
    let (s, t) = segment_params(p0, p1, q0, q1);
    let cp = add(p0, mul(sub(p1, p0), s));
    let cq = add(q0, mul(sub(q1, q0), t));
    (len(sub(cp, cq)), cp, cq)
}

/// Where along each piece (0 to 1) the closest points of `p0`–`p1` and
/// `q0`–`q1` lie (Ericson, Real-Time Collision Detection, 5.1.9). Parallel
/// pieces take the first piece's start where it can.
pub fn segment_params(p0: V3, p1: V3, q0: V3, q1: V3) -> (f64, f64) {
    let d1 = sub(p1, p0);
    let d2 = sub(q1, q0);
    let r = sub(p0, q0);
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    const TINY: f64 = 1e-12;
    if a <= TINY && e <= TINY {
        (0.0, 0.0)
    } else if a <= TINY {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = dot(d1, r);
        if e <= TINY {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = dot(d1, d2);
            let denom = a * e - b * b;
            let mut s = if denom > TINY * a * e {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    }
}

/// The closest point to `v` on the piece `a`–`b`.
pub fn closest_on_segment(v: V3, a: V3, b: V3) -> V3 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    if l2 <= 0.0 {
        return a;
    }
    let u = (dot(sub(v, a), ab) / l2).clamp(0.0, 1.0);
    add(a, mul(ab, u))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hypot_is_the_browsers_to_the_bit() {
        // Bits from Node's `Math.hypot`; the last differs from a plain
        // root of the sum of squares.
        for (v, bits) in [
            (&[0.1, 0.2, 0.3][..], 0x3fd7_f254_dab9_cc3b_u64),
            (&[3.0, 4.0, 12.0][..], 0x402a_0000_0000_0000),
            (&[1e-3, 7.123456789, -2.5][..], 0x401e_3299_56a7_4448),
            (&[123.456, -0.000789, 98.7654321][..], 0x4063_c33d_296d_bbcd),
            (&[0.7, 0.1][..], 0x3fe6_a09e_667f_3bcd),
        ] {
            assert_eq!(hypot(v).to_bits(), bits, "{v:?}");
        }
        assert_eq!(hypot(&[0.0, 0.0]), 0.0);
        assert!(hypot(&[1.0, f64::NAN]).is_nan());
    }

    #[test]
    fn segments_apart_and_crossing() {
        let (d, _, _) = segment_segment(
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [5.0, -5.0, 3.0],
            [5.0, 5.0, 3.0],
        );
        assert_eq!(d, 3.0);
        let (d, _, _) = segment_segment(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
        );
        assert_eq!(d, 2.0);
        // Parallel pieces side by side.
        let (d, _, _) = segment_segment(
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [1.0, 2.0, 0.0],
            [3.0, 2.0, 0.0],
        );
        assert_eq!(d, 2.0);
    }

    #[test]
    fn turn_is_right_handed() {
        let v = turn([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], PI / 2.0);
        assert!((v[0]).abs() < 1e-15 && (v[1] - 1.0).abs() < 1e-15);
    }
}
