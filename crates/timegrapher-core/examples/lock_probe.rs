//! Throwaway probe: how often a library just let go of opens read-only.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use timegrapher_core::library::{Library, Watch};
fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let busy: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let end = Instant::now() + Duration::from_secs(secs);
    let said: Arc<Mutex<BTreeMap<String, usize>>> = Arc::default();
    let slowest = Arc::new(Mutex::new((Duration::ZERO, 0usize, 0usize)));
    let mut ts: Vec<_> = (0..busy)
        .map(|_| std::thread::spawn(move || while Instant::now() < end { std::hint::spin_loop() }))
        .collect();
    for t in 0..4 {
        let (said, slowest) = (said.clone(), slowest.clone());
        ts.push(std::thread::spawn(move || {
            let mut n = 0;
            while Instant::now() < end {
                n += 1;
                let base = std::env::temp_dir().join(format!("otg-probe-{}-{t}-{n}", std::process::id()));
                let root = base.join("Timegrapher Data");
                let mut lib = match Library::create(&root) { Ok(l) => l, Err(e) => { *said.lock().unwrap().entry(format!("create: {}", e.replace(&base.display().to_string(), "."))).or_default() += 1; continue } };
                let first = lib.read_only.clone();
                if let Err(e) = lib.add(&Watch::new("W")) { *said.lock().unwrap().entry(format!("add: {} (read_only {first:?})", e.replace(&base.display().to_string(), "."))).or_default() += 1; }
                drop(lib);
                let began = Instant::now();
                let why = match Library::open(&root) { Ok(l) => l.read_only.clone().unwrap_or("fine".into()), Err(e) => format!("open: {e}") };
                let took = began.elapsed();
                *said.lock().unwrap().entry(why.replace(&base.display().to_string(), ".")).or_default() += 1;
                let mut s = slowest.lock().unwrap();
                s.0 = s.0.max(took); s.1 += 1; s.2 += usize::from(took >= Duration::from_millis(50));
                drop(s);
                let _ = std::fs::remove_dir_all(&base);
            }
        }));
    }
    ts.into_iter().for_each(|t| t.join().unwrap());
    println!("busy {busy}: {:?}; slowest open, opens, over 50 ms: {:?}", said.lock().unwrap(), slowest.lock().unwrap());
}
