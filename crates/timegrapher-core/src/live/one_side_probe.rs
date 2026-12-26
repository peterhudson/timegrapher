use super::*;
use crate::synth::{generate, SynthConfig};

pub(super) fn half(bph: u32, snr: f64, whole: f64, to: f64, seed: u64) -> Vec<f32> {
    let make = |gain: f64| {
        let mut w = SynthConfig { duration_s: to, bph, snr_db: snr, rate_s_per_day: 5.0, seed, ..Default::default() };
        w.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&w, |_| 280.0, |_| 0.0).samples
    };
    let mut s = make(1.0);
    let hush = make(0.0);
    let bps = f64::from(bph) / 3600.0;
    for i in (whole * 48_000.0) as usize..s.len() {
        let k = (i as f64 / 48_000.0 - 0.05) * bps * (1.0 + 5.0 / 86_400.0);
        if k.round() % 2.0 != 0.0 { s[i] = hush[i]; }
    }
    s
}

#[test]
#[ignore]
fn probe() {
    let e = |n: &str, d: f64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (bph, snr, whole, to) = (e("P_BPH", 21600.) as u32, e("P_SNR", 25.), e("P_WHOLE", 60.), e("P_TO", 300.));
    let s = half(bph, snr, whole, to, e("P_SEED", 1.) as u64);
    let mut cfg = LiveConfig::default();
    if e("P_AUTO", 0.) == 0. { cfg.analysis.bph = Some(bph); }
    let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
    let mut next = 5.0;
    for c in s.chunks(4_800) {
        live.push(c);
        let t = live.duration_s();
        if t >= next {
            next += 5.0;
            let r = live.reading_at(t, 20.0);
            let b: Vec<_> = live.beats().iter().filter(|b| b.is_good() && b.time > t - 20.0).collect();
            let ev = b.iter().filter(|b| b.index % 2 == 0).count();
            let pairs = b.windows(2).filter(|w| w[1].index - w[0].index == 1).count();
            let why = measure::no_watch_reason_in(&r.caveats);
            println!("{t:6.1} bph {:?} heard {} finding {} wait {} listen {} used {} rate {:?} amp {:?} be {:?} why {:?} scat {:?} | good {} ev {} pairs {} last {:.1} breaks {} | own {:?}", r.bph, r.watch_heard as u8, r.finding_beat as u8, r.fit_waiting as u8, r.listening.is_some() as u8, r.beats_used, r.rate_s_per_day.map(|x| (x*10.).round()/10.), r.amplitude_deg.map(|x| x.round()), r.beat_error_unlock_ms.or(r.beat_error_ms).map(|x|(x*100.).round()/100.), why, r.timing_scatter_fraction.map(|x| (x*1000.).round()/1000.), b.len(), ev, pairs, b.last().map_or(0., |b| b.time), live.breaks().iter().filter(|x| **x > t - 20.0).count(), {
                let good: Vec<Beat> = b.iter().map(|x| **x).collect();
                let side = i64::from(2 * ev < good.len());
                let own: Vec<Beat> = good.iter().filter(|b| b.index.rem_euclid(2) == side).map(|b| Beat { index: b.index.div_euclid(2), ..*b }).collect();
                let f = crate::timing::fit(&own, bph / 2);
                let pl = own.last().map_or(0, |l| l.index - own[0].index + 1);
                (own.len(), pl, f.map(|f| (f.jitter_us / (3600.0 / f64::from(bph) * 1e4)).round()), good.windows(2).map(|w| w[1].time - w[0].time).fold(0.0, f64::max))
            });
        }
    }
}

#[test]
#[ignore]
fn sweep() {
    use std::collections::BTreeMap;
    let jobs: Vec<(u32, f64, f64)> = [18_000u32, 21_600, 28_800, 36_000].into_iter()
        .flat_map(|b| [12.0, 16.0, 20.0, 25.0, 30.0].map(|s| (b, s)))
        .flat_map(|(b, s)| [40.0, 1e9].map(|w| (b, s, w))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(bph, snr, whole)) = jobs.get(i) else { return };
                let s = half(bph, snr, whole, 160.0, 7);
                let mut cfg = LiveConfig::default();
                cfg.analysis.bph = Some(bph);
                let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
                let mut tally: BTreeMap<String, (usize, f64, f64, f64, f64)> = BTreeMap::new();
                let mut at = 64.0;
                for c in s.chunks(4_800) {
                    live.push(c);
                    let t = live.duration_s();
                    if t < at { continue; }
                    at += 4.0;
                    let r = live.reading_at(t, 20.0);
                    let b: Vec<_> = live.beats().iter().filter(|b| b.is_good() && b.time > t - 20.0).collect();
                    let pairs = b.windows(2).filter(|w| w[1].index - w[0].index == 1).count();
                    let share = pairs as f64 / b.len().max(1) as f64;
                    let ev = b.iter().filter(|b| b.index % 2 == 0).count() as f64 / b.len().max(1) as f64;
                    let k = if r.watch_heard { format!("heard rate:{} amp:{}", r.rate_s_per_day.is_some(), r.amplitude_deg.is_some()) }
                        else if r.finding_beat { "finding".into() }
                        else { format!("none {:?} used0:{} scat:{}", measure::no_watch_reason_in(&r.caveats), r.beats_used == 0, r.timing_scatter_fraction.is_some()) };
                    let e = tally.entry(k).or_insert((0, 1.0, 0.0, 0.0, 0.0));
                    e.0 += 1; e.1 = e.1.min(share); e.2 = e.2.max(share);
                    e.3 = e.3.max(ev.max(1.0 - ev)); e.4 = e.4.max(r.rate_s_per_day.map_or(0.0, |x| (x - 5.0).abs()));
                }
                let mut o = format!("{bph} {snr} {}\n", if whole > 1e6 { "HEALTHY" } else { "one side" });
                for (k, v) in tally { o += &format!("    {:3} {k}  pairs {:.2}..{:.2} fuller side max {:.2} rate off max {:.1}\n", v.0, v.1, v.2, v.3, v.4); }
                println!("{o}");
            });
        }
    });
}

#[test]
#[ignore]
fn corpus() {
    use std::collections::BTreeMap;
    let dirs: Vec<_> = std::fs::read_dir("/tmp/corpus/takes").unwrap().map(|d| d.unwrap().path()).collect();
    let jobs: Vec<_> = dirs.iter().flat_map(|d| [(d, false), (d, true)]).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| { for _ in 0..4 { sc.spawn(|| loop {
        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(&(d, mute)) = jobs.get(i) else { return };
        let mut fl: Vec<_> = std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "flac")).collect();
        fl.sort();
        let mut r = claxon::FlacReader::open(&fl[0]).unwrap();
        let (fs, ch) = (r.streaminfo().sample_rate, r.streaminfo().channels as usize);
        let full = (1i64 << (r.streaminfo().bits_per_sample - 1)) as f32;
        let mut s: Vec<f32> = r.samples().step_by(ch).take(fs as usize * 280).map(|x| x.unwrap() as f32 / full).collect();
        let name = d.file_name().unwrap().to_string_lossy().to_string();
        let bph = if name.contains("reverso") || name.contains("omega3861") || name.contains("nh35") || name.contains("peacock") { 21_600 } else { 28_800 };
        let cfg = || { let mut c = LiveConfig::default(); c.analysis.bph = Some(bph); c };
        if mute {
            let mut a = LiveAnalyzer::new(fs, cfg());
            for c in s.chunks(4_800) { a.push(c); }
            let half = 0.4 * 3600.0 / f64::from(bph);
            let n = (2.0 * half * f64::from(fs)) as usize;
            // Noise from the quiet 20 ms before each lost beat.
            let q = (0.02 * f64::from(fs)) as usize;
            for b in a.beats().iter().filter(|b| b.index.rem_euclid(2) == 1 && b.time > 60.0) {
                let at = ((b.time - 0.02) * f64::from(fs)) as usize;
                let quiet: Vec<f32> = s[at - q * 3 / 2..at - q / 2].to_vec();
                for k in 0..n { if at + k < s.len() { s[at + k] = quiet[if (k / q) % 2 == 0 { k % q } else { q - 1 - k % q }]; } }
            }
        }
        let mut live = LiveAnalyzer::new(fs, cfg()).with_figures_as_file();
        let mut tally: BTreeMap<String, usize> = BTreeMap::new();
        let mut at = if mute { 84.0 } else { 4.0 };
        for c in s.chunks(4_800) {
            live.push(c);
            let t = live.duration_s();
            if t < at { continue; }
            at += 4.0;
            for avg in [2.0, 20.0, 60.0] {
                let r = live.reading_at(t, avg);
                let k = if r.listening.is_some() { "listening".into() } else if r.rate_s_per_day.is_some() { "rate".into() } else if r.finding_beat { "finding".into() } else { format!("{:?}", measure::no_watch_reason_in(&r.caveats)) };
                if mute && (k == "finding" || k == "None") && (name.starts_with("daytona") || name.starts_with("reverso")) {
                    let g: Vec<Beat> = live.beats().iter().filter(|b| b.is_good() && b.time > t - 20.0 && b.time <= t).copied().collect();
                    let ev = g.iter().filter(|b| b.index % 2 == 0).count();
                    let pairs = g.windows(2).filter(|w| w[1].index - w[0].index == 1).count();
                    println!("  {name} {t:.0} avg {avg} {k} heard {} used {} wait {} good {} ev {ev} pairs {pairs} last {:.1} breaks {:?} cuts {:.1} asfile {}", r.watch_heard, r.beats_used, r.fit_waiting, g.len(), g.last().map_or(0.0, |b| b.time), live.breaks().iter().filter(|x| **x > t - 20.0).map(|x| x.round()).collect::<Vec<_>>(), live.heard_cuts(t).look_back_from(t), live.reads_as_file());
                }
                *tally.entry(k).or_default() += 1;
            }
        }
        println!("{name} {bph} {} {tally:?}", if mute { "MUTED" } else { "" });
    }); } });
}
