//! How far live's figures trail the sound (Norm's ruling on #1987), timed
//! on the wall clock. The read uses every core, so it is timed in a test
//! binary of its own: cargo runs test binaries one after another, and no
//! other test shares the cores while it reads (#3244).
//!
//! Runs where `TIMEGRAPHER_CORPUS` is set.

use std::path::PathBuf;
use std::time::Instant;
use timegrapher_core::audio::load;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::stream::{analyze_samples, StreamConfig};

/// The ETA 2824 on its holder, as `equivalence.rs` reads it (`USB_TAKE`).
const TAKE: &str = "eta2824_holder_DU_30min";

/// Heard as it comes nothing waits: the figures trail by two reads at
/// most, which must stay within this.
const LIVE_LAG_MAX_S: f64 = 2.0;

/// Live listening to the take until it builds its template again (#1327):
/// the longest read live makes, of the most heard before the switch, is
/// timed, and twice it is within [`LIVE_LAG_MAX_S`]. A runner other jobs
/// share counts their queue for cores in the wall clock, so CI sets
/// `OTG_SHARED_RUNNER` there and the check is skipped (#2609).
#[test]
fn live_figures_trail_the_sound_by_two_reads_within_the_cap() {
    let Some(corpus) = std::env::var_os("TIMEGRAPHER_CORPUS").map(PathBuf::from) else {
        eprintln!("SKIP: set TIMEGRAPHER_CORPUS to time live's read of a corpus take");
        return;
    };
    let path = corpus.join("takes").join(TAKE).join("take_part01-001.flac");
    let a = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let fs = a.sample_rate;
    let block = fs as usize / 10;
    let mut live = LiveAnalyzer::new(fs, LiveConfig::default());
    let mut heard_most = 0;
    for (i, c) in a.samples.chunks(block).enumerate() {
        live.push(c);
        if live.template_switch_s().is_some() {
            break;
        }
        heard_most = (i * block + c.len()).min(a.samples.len());
    }
    assert!(heard_most > 0, "live built its template again at once");
    let t0 = Instant::now();
    let _ = analyze_samples(&a.samples[..heard_most], fs, &StreamConfig::default());
    let read = t0.elapsed().as_secs_f64();
    eprintln!(
        "switch after {:.1} s heard: its read {read:.3} s, so the figures lag the sound by \
         {:.3} s at most",
        heard_most as f64 / f64::from(fs),
        2.0 * read
    );
    if std::env::var_os("OTG_SHARED_RUNNER").is_some_and(|v| !v.is_empty()) {
        eprintln!("the lag check is skipped on a shared runner");
        return;
    }
    assert!(
        2.0 * read <= LIVE_LAG_MAX_S,
        "the figures trail by {} s",
        2.0 * read
    );
}
