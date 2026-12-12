//! Laying the cables new at 6 down, exactly as the frozen page lays them
//! (#3135, 7636630711): from straight, 200 then 150 of its damped
//! Gauss-Newton steps, cable by cable, with its extra solves while deep and
//! the microphone cable's slide over the desk's edge. The cables' topology
//! at 6 down is whatever this gives (Norm 200, 7636050246, item 4); the
//! rest solver ([`crate::rest`]) then brings them to rest. Nothing else
//! uses this method: from straight, the cables start threaded through the
//! stand's parts, and the page's method is what unthreads them the way the
//! approved page showed.

use crate::cables::{End, Leg, Obstacles, Rope, Shape, POINTS};
use crate::contact::{self, Contact, Other};
use crate::geom::{self, add, cross, dot, mul, sub, V3};

/// The page's laying: steps per cable in its two runs, and its extra
/// solves while deep.
pub const PAGE_RUNS: [usize; 2] = [200, 150];
pub const PAGE_DEEP_RETRIES: usize = 10;
pub const PAGE_RETRY_STEPS: usize = 4;
/// A Cholesky pivot this small or less: the page's damping goes up.
const PAGE_PIVOT_FLOOR: f64 = 1e-12;

enum Misfit {
    Point {
        j: usize,
        dir: usize,
    },
    Contact {
        j: usize,
        mid: bool,
        normal: V3,
        arm: Option<V3>,
    },
    Twist {
        u: V3,
    },
}

struct Residual {
    what: Misfit,
    r: f64,
    w: f64,
    /// Its share of the energy, half `w` r².
    e: f64,
}

impl Residual {
    fn spring(what: Misfit, r: f64, w: f64) -> Residual {
        Residual {
            what,
            r,
            w,
            e: 0.5 * w * r * r,
        }
    }
}

/// Plug weights over the bending stiffness: a servo cable's plug, and the
/// microphone cable's desk edge (frozen page).
const PLUG_WEIGHT_FLAT: f64 = 40.0;
const PLUG_WEIGHT_ROUND: f64 = 10.0;
/// The far plug's twist weight over the twist stiffness.
const TWIST_WEIGHT: f64 = 4.0;
/// A contact's weight over the bending stiffness.
const CONTACT_WEIGHT: f64 = 20.0;

fn cholesky_solve(h: &[f64], g: &[f64], m: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0; m * m];
    for i in 0..m {
        for j in 0..=i {
            let mut s = h[i * m + j];
            for k in 0..j {
                s -= l[i * m + k] * l[j * m + k];
            }
            if i == j {
                if s <= PAGE_PIVOT_FLOOR {
                    return None;
                }
                l[i * m + i] = s.sqrt();
            } else {
                l[i * m + j] = s / l[j * m + j];
            }
        }
    }
    let mut y = vec![0.0; m];
    for i in 0..m {
        let mut s = g[i];
        for k in 0..i {
            s -= l[i * m + k] * y[k];
        }
        y[i] = s / l[i * m + i];
    }
    let mut x = vec![0.0; m];
    for i in (0..m).rev() {
        let mut s = y[i];
        for k in i + 1..m {
            s -= l[k * m + i] * x[k];
        }
        x[i] = s / l[i * m + i];
    }
    Some(x)
}

impl Rope {
    fn page_residuals(
        &self,
        s: &Shape,
        b: End,
        o: &Obstacles,
        others: &[Other],
    ) -> (Vec<Residual>, Vec<Contact>) {
        let n = POINTS;
        let mut out = Vec::new();
        let w = self.kb
            * if self.make.flat {
                PLUG_WEIGHT_FLAT
            } else {
                PLUG_WEIGHT_ROUND
            };
        let b2 = add(b.at, mul(b.out, self.seg));
        for (j, target) in [(n - 1, b.at), (n - 2, b2)] {
            for (dir, t) in target.iter().enumerate() {
                out.push(Residual::spring(
                    Misfit::Point { j, dir },
                    s.p[j][dir] - t,
                    w,
                ));
            }
        }
        if self.make.flat {
            let d1 = s.frames[n - 2][0];
            let u = cross(mul(b.out, -1.0), b.width);
            out.push(Residual::spring(
                Misfit::Twist { u },
                dot(d1, u),
                self.kt * TWIST_WEIGHT,
            ));
        }
        let cw = self.kb * CONTACT_WEIGHT;
        let found = contact::page_contacts(self.make, s, o, others);
        for c in &found {
            out.push(Residual::spring(
                Misfit::Contact {
                    j: c.piece,
                    mid: c.at != 0.0,
                    normal: c.normal,
                    arm: c.arm,
                },
                -c.depth,
                cw,
            ));
        }
        (out, found)
    }

    fn page_energy(&self, th: &[f64], s: &Shape, res: &[Residual]) -> f64 {
        let mut e = 0.0;
        for (k, t) in th.iter().enumerate() {
            e += 0.5 * self.stiffness(k) * t * t;
        }
        for p in &s.p[2..] {
            e += self.seg * p[2];
        }
        for r in res {
            e += r.e;
        }
        e
    }

    /// Keep each joint within the bend limit (a flat cable's easy bend;
    /// a round cable's bend either way).
    fn page_limit(&self, t: &mut [f64]) {
        let l = self.th_max;
        for k in (0..t.len()).step_by(2) {
            if self.make.flat {
                t[k + 1] = t[k + 1].clamp(-l, l);
            } else {
                let r = geom::hypot2(t[k], t[k + 1]);
                if r > l {
                    t[k] *= l / r;
                    t[k + 1] *= l / r;
                }
            }
        }
    }

    /// One residual's row of the Jacobian (zero past the joints that move
    /// it), and how many of its entries can be non-zero.
    fn page_jacobian_row(&self, s: &Shape, r: &Residual, jac: &mut [f64]) -> usize {
        let (m, n) = (jac.len(), POINTS);
        jac.iter_mut().for_each(|x| *x = 0.0);
        match r.what {
            Misfit::Twist { u } => {
                let d1 = s.frames[n - 2][0];
                for (x, axis) in jac.iter_mut().zip(&s.axes) {
                    *x = dot(cross(*axis, d1), u);
                }
                m
            }
            Misfit::Point { j, dir } => {
                for (k, x) in jac.iter_mut().enumerate() {
                    let jj = k / 2 + 1;
                    if jj >= j {
                        break;
                    }
                    *x = cross(s.axes[k], sub(s.p[j], s.p[jj]))[dir];
                }
                m.min(2 * (j - 1))
            }
            Misfit::Contact {
                j,
                mid,
                normal,
                arm,
            } => {
                let p = &s.p;
                let pj = if mid {
                    mul(add(p[j], p[j + 1]), 0.5)
                } else {
                    p[j]
                };
                let top = if mid { j + 1 } else { j };
                for (k, x) in jac.iter_mut().enumerate() {
                    let jj = k / 2 + 1;
                    if jj >= top {
                        break;
                    }
                    let own = mid && jj == j;
                    let dp = cross(s.axes[k], sub(if own { p[j + 1] } else { pj }, p[jj]));
                    let dq = if own { mul(dp, 0.5) } else { dp };
                    *x = dot(normal, dq);
                }
                if let Some(arm) = arm {
                    for (x, axis) in jac.iter_mut().zip(&s.axes).take(m.min(2 * j)) {
                        *x -= dot(normal, cross(*axis, arm));
                    }
                    return m.min(2 * j);
                }
                m.min(2 * (top - 1))
            }
        }
    }

    /// The energy's gradient and Gauss-Newton matrix at `th`.
    fn page_system(&self, th: &[f64], s: &Shape, res: &[Residual]) -> (Vec<f64>, Vec<f64>) {
        let (m, n) = (th.len(), POINTS);
        let mut g = vec![0.0; m];
        let mut h = vec![0.0; m * m];
        for k in 0..m {
            let kk = self.stiffness(k);
            g[k] += kk * th[k];
            h[k * m + k] += kk;
        }
        // Gravity: each joint's angles move every point beyond it.
        let (mut f, mut moment) = ([0.0; 3], [0.0; 3]);
        for j in (1..n).rev() {
            if j >= 2 {
                let fj = [0.0, 0.0, self.seg];
                f = add(f, fj);
                moment = add(moment, cross(s.p[j], fj));
            }
            if j <= n - 2 {
                let torque = sub(moment, cross(s.p[j], f));
                for k in [2 * (j - 1), 2 * (j - 1) + 1] {
                    g[k] += dot(s.axes[k], torque);
                }
            }
        }
        let mut jac = vec![0.0; m];
        for r in res {
            let top = self.page_jacobian_row(s, r, &mut jac);
            for a in 0..top {
                let ja = jac[a];
                // Skipped as the page skips a falsy entry: zero, or NaN.
                if ja == 0.0 || ja.is_nan() {
                    continue;
                }
                g[a] += r.w * r.r * ja;
                let wa = r.w * ja;
                for bb in 0..top {
                    h[a * m + bb] += wa * jac[bb];
                }
            }
        }
        (g, h)
    }

    /// `iters` damped Gauss-Newton steps toward rest between `a` and `b`,
    /// meeting the parts `o` and the cables `others`.
    fn page_solve(&mut self, a: End, b: End, o: &Obstacles, others: &[Other], iters: usize) {
        let m = self.th.len();
        let mut th = self.th.clone();
        let mut s = self.lay(a, &th);
        let (mut res, mut found) = self.page_residuals(&s, b, o, others);
        let mut e = self.page_energy(&th, &s, &res);
        for _ in 0..iters {
            let (g, h) = self.page_system(&th, &s, &res);
            let mut accepted = false;
            for _ in 0..8 {
                let mut hl = h.clone();
                for k in 0..m {
                    hl[k * m + k] += self.lam * (h[k * m + k] + 1.0);
                }
                let neg: Vec<f64> = g.iter().map(|v| -v).collect();
                let Some(d) = cholesky_solve(&hl, &neg, m) else {
                    self.lam *= 10.0;
                    continue;
                };
                let mut t2: Vec<f64> = th.iter().zip(&d).map(|(t, d)| t + d).collect();
                self.page_limit(&mut t2);
                let s2 = self.lay(a, &t2);
                let (r2, f2) = self.page_residuals(&s2, b, o, others);
                let e2 = self.page_energy(&t2, &s2, &r2);
                if e2 <= e {
                    (th, s, res, found, e) = (t2, s2, r2, f2, e2);
                    self.lam = (self.lam / 3.0).max(1e-6);
                    accepted = true;
                    break;
                }
                self.lam *= 4.0;
            }
            if !accepted {
                break;
            }
        }
        self.att = sub(b.at, s.p[POINTS - 1]);
        self.th = th;
        self.shape = s;
        self.shaped = true;
        self.contacts = found;
    }
}

/// The page's laying of `ropes` at 6 down (its `setup`): two runs, each
/// cable in turn meeting only the cables solved before it in the first.
pub(crate) fn lay(ropes: &mut crate::cables::Ropes, s: &crate::pose::State) {
    let e = crate::cables::ends(s);
    let o = crate::cables::obstacles(s);
    let mut lam = [1e-3; 3];
    for steps in PAGE_RUNS {
        for i in 0..ropes.0.len() {
            let others = ropes.others(i);
            let (which, rope) = &mut ropes.0[i];
            let (a, b) = which.ends(&e);
            let l = &mut lam[i];
            let mut go = |rope: &mut Rope, n: usize| {
                rope.lam = *l;
                rope.page_solve(a, b, &o, &others, n);
                *l = rope.lam;
            };
            go(rope, steps);
            for _ in 0..PAGE_DEEP_RETRIES {
                if !rope.deep() {
                    break;
                }
                go(rope, PAGE_RETRY_STEPS);
            }
            if rope.make.spare > 0.0 {
                // The page's steps for a pull over the edge, a give-back,
                // and the solve after undoing a give-back.
                crate::cables::spare(rope, &mut |r: &mut Rope, leg| {
                    go(r, match leg {
                        Leg::Pull => 6,
                        Leg::GiveBack => 4,
                        Leg::Undo => 2,
                    });
                    true
                });
            }
        }
    }
}
