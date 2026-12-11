//! Every cable point of the states given on stdin (one `r t tube cradle`
//! per line), one line per state: the points' f64 values, then the
//! microphone cable's length over the desk's edge.

use std::io::BufRead;
use timegrapher_stand_model::{Solver, State};

fn main() {
    let mut solver = Solver::new();
    for line in std::io::stdin().lock().lines() {
        let v: Vec<f64> = line
            .unwrap()
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let s = State {
            rotation_deg: v[0],
            tilt_deg: v[1],
            tube_joint_deg: v[2],
            cradle_joint_deg: v[3],
        };
        let solved = solver.at(&s).unwrap();
        let mut out: Vec<String> = Vec::new();
        for (_, rope) in &solved.ropes.0 {
            for p in &rope.shape.p {
                out.extend(p.iter().map(|x| format!("{x:?}")));
            }
        }
        out.push(format!("{:?}", solved.ropes.0[2].1.ext));
        println!("{}", out.join(" "));
    }
}
