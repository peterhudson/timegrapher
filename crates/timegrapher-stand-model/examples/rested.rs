//! For each state on stdin (`r t tube cradle`): whether every solve came
//! to rest, the plug gaps, the deepest contact, and the time taken.
use std::io::BufRead;
use timegrapher_stand_model::{checks, Model, Solver, State};

fn main() {
    let mut solver = Solver::new();
    let model = Model::reference();
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let v: Vec<f64> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let s = State {
            rotation_deg: v[0],
            tilt_deg: v[1],
            tube_joint_deg: v[2],
            cradle_joint_deg: v[3],
        };
        let t0 = std::time::Instant::now();
        let solved = solver.at(&s).unwrap().clone();
        let dt = t0.elapsed().as_secs_f64();
        let r = checks::check(&model, &solved);
        println!(
            "{line}: show {} rested {:?} gaps {:.3?} depth {:.3?} settle {:.4?} over {:.3?} faded {} {:.2}s deepest {:?}\n  word {:?}",
            r.can_show(), r.rested, r.plug_gap_mm, r.depth_mm, r.settle_mm, r.bend_over, r.faded_from, dt, r.deepest, r.word
        );
    }
}
