//! Writes a few well-formed inputs for each target to `corpus/<target>/`,
//! for libFuzzer to start from: `cargo run --release --bin seeds` in this
//! folder, before the first `cargo fuzz run`.
use flate2::read::GzDecoder;
use std::io::Read;
use std::path::Path;
use timegrapher_core::analysis_take;
use timegrapher_core::audio::Audio;
use timegrapher_core::session::Manifest;
use timegrapher_core::stream::StreamConfig;
use timegrapher_core::synth::{generate, SynthConfig};

#[path = "fuzz_targets/common.rs"]
mod common;

fn seed(target: &str, name: &str, data: &[u8]) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join(target);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), data).unwrap();
}

fn main() {
    let manifests = [
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\nclock = \"clock.csv\"\n",
        "audio = false\nbph = 21600\nlift_known = false\ncard_ppm_fast = 3.5\nsettle_s = 20\nmeasure_s = 60\n\
         wheels = { \"third wheel\" = 450.0 }\n\n\
         [[recording]]\nfile = \"du.flac\"\nposition = \"DU\"\nwind_h = 0\nstart_s = 5\nend_s = 50\n\
         masked = [[10.0, 12.5], [30.0, 31.0]]\n\n\
         [[recording]]\nfile = \"cu.flac\"\nposition = \"CU\"\nsettle_s = 0\n\n\
         [[recorded]]\nposition = \"DU\"\nstart_s = 0\nend_s = 50\n",
    ];
    for (i, text) in manifests.iter().enumerate() {
        let m: Manifest = toml::from_str(text).unwrap();
        m.validate_analysis_inputs().unwrap();
        seed("session_toml", &format!("seed-{i}"), text.as_bytes());
    }

    // A minute and a half with a clock log of its own (one line a second,
    // the way the recorder writes one) and the same log without a header.
    let mut log = String::from("audio_frames,unix_ns\n");
    let mut bare = String::new();
    for s in 0..90u64 {
        let ns = 1_790_000_000_000_000_000 + s * 1_000_000_013;
        log.push_str(&format!("{},{ns}\n", s * 48_000));
        bare.push_str(&format!("{}.0,{}\n", s, ns as f64 / 1e9));
    }
    // Each seed is checked to read, so that the fuzzing starts past the
    // readers' first checks.
    for text in [&log, &bare] {
        let pairs = timegrapher_core::clock::parse_log(text, 48_000, 2).unwrap();
        timegrapher_core::clock::ClockFit::new(&pairs).unwrap();
    }
    seed(
        "clock_log",
        "seed-header",
        &[[1u8].as_slice(), log.as_bytes()].concat(),
    );
    seed(
        "clock_log",
        "seed-bare",
        &[[1u8].as_slice(), bare.as_bytes()].concat(),
    );

    let zip = common::scratch("seeds").join("bundle.zip");
    timegrapher_core::archive::write_zip(
        &zip,
        &[
            (
                "bundle.json".into(),
                b"{\"format\":\"timegrapher.bundle/1\"}".to_vec(),
            ),
            ("report/session.json".into(), b"{\"readings\":[]}".to_vec()),
            (
                "report/session.toml".into(),
                manifests[0].as_bytes().to_vec(),
            ),
        ],
    )
    .unwrap();
    timegrapher_core::archive::read_zip(&zip).unwrap();
    seed("report_zip", "seed-0", &std::fs::read(&zip).unwrap());

    // A take kept as its analysis: a short synthesized watch, measured as
    // the app measures one it keeps without its sound.
    let wav = common::scratch("seeds").join("watch.wav");
    let audio = generate(
        &SynthConfig {
            duration_s: 30.0,
            rate_s_per_day: 6.0,
            beat_error_ms: 0.4,
            ..Default::default()
        },
        |_| 275.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let m: Manifest = toml::from_str(manifests[0]).unwrap();
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(28800);
    cfg.analysis.amplitude.lift_deg = 52.0;
    let stored = analysis_take::measure(
        &[wav.as_path()],
        &cfg,
        &analysis_take::shape_stretches(&m, 30.0),
        serde_json::json!({"name": "timegrapher", "version": "fuzz", "git_hash": "seed"}),
        |_| {},
    )
    .unwrap();
    let files = analysis_take::files(&stored).unwrap();
    let get = |name: &str| files.iter().find(|f| f.0 == name).unwrap().1.clone();
    let gunzip = |b: Vec<u8>| {
        let mut out = Vec::new();
        GzDecoder::new(&b[..]).read_to_end(&mut out).unwrap();
        out
    };
    let parts = [
        get(analysis_take::HEADER),
        gunzip(get(analysis_take::BEATS)),
        gunzip(get(analysis_take::WINDOWS)),
        gunzip(get(analysis_take::PROFILES)),
    ];
    let take = common::scratch("seeds").join("take");
    analysis_take::write(&take, &stored).unwrap();
    analysis_take::read(&take).unwrap();
    seed("analysis_take", "seed-0", &parts.join(common::SPLIT));
    let raw = [
        get(analysis_take::HEADER),
        get(analysis_take::BEATS),
        get(analysis_take::WINDOWS),
        get(analysis_take::PROFILES),
    ];
    seed(
        "analysis_take",
        "seed-raw",
        &[b"!".as_slice(), &raw.join(common::SPLIT)].concat(),
    );

    // Real watch sound (the core test fixture, CC0), as 24-bit mono at
    // gains 1, 4, 32 and 512: flacenc once wrote the last three in up to
    // 1,400 times their plain size.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/timegrapher-core/tests/fixtures/aquanaut324_DU_1s.flac");
    let real: Vec<i32> = claxon::FlacReader::open(&fixture)
        .unwrap()
        .samples()
        .map(Result::unwrap)
        .collect();
    let as_24: Vec<u8> = real
        .iter()
        .flat_map(|&v| (v << 8).to_be_bytes()[1..].to_vec())
        .collect();
    for gain in [0u8, 2, 5, 9] {
        let pick = 2 | gain << 3;
        seed(
            "flac_encode",
            &format!("real-x{}", 1u32 << gain),
            &[&[pick], as_24.as_slice()].concat(),
        );
    }

    seed_stores(&stored);
    seed_parts(&stored);

    // The sound files: a take's own WAV, another WAV and the fixture.
    let short = Audio {
        samples: audio.samples[..4000].to_vec(),
        ..audio
    };
    timegrapher_core::audio::write_wav(&wav, &short).unwrap();
    let plain = std::fs::read(&wav).unwrap();
    let flac = std::fs::read(&fixture).unwrap();
    for (name, pick, bytes) in [("own", 0u8, &plain), ("wav", 1, &plain), ("flac", 2, &flac)] {
        seed("audio_file", name, &[&[pick], bytes.as_slice()].concat());
    }
    for (name, pick, bytes) in [("wav", 0u8, &plain), ("flac", 1, &flac)] {
        seed(
            "sound_analysis",
            name,
            &[&[pick], bytes.as_slice()].concat(),
        );
    }
    // 20 s of the watch at 48 kHz, even, then with every kind of trouble.
    let even = [&[2u8 | 16 | 4, 4, 0], [0x69u8; 14].as_slice()].concat();
    let rough: Vec<u8> = (0..16).map(|i| i << 4 | 9).collect();
    seed("sound_analysis", "even", &even);
    seed(
        "sound_analysis",
        "rough",
        &[&[2u8 | 16, 4, 0], rough.as_slice()].concat(),
    );

    seed_take_folder();
}

/// What the settings folder keeps, each checked to read.
fn seed_stores(stored: &analysis_take::Stored) {
    use timegrapher_core::plan::{store, Plan, Run, RunDownPositions, Step, Until};
    use timegrapher_core::session::Position;
    use timegrapher_core::{beat_cache, calibre_store, clockstore, library, poise_balance};
    let put = |name: &str, pick: u8, bytes: &[u8]| {
        seed("stores", name, &[&[pick], bytes].concat());
    };
    let dir = common::scratch("seeds");
    let file = dir.join("store.json");

    let set = |s: &str| serde_json::from_str(s).unwrap();
    let steps = vec![
        Step::positions_test(serde_json::from_str("\"24-hours-after\"").unwrap()),
        Step::dynamic_poise(),
        Step::cycle(set("\"cycle-six\""), Until::FallenBy { deg: 70.0 }),
        Step::cycle(set("{\"chosen\":[\"CH\"]}"), Until::Steady),
        Step::cycle(RunDownPositions::One("CL".into()), Until::Stops),
    ];
    let plan = Plan {
        name: "P".into(),
        steps,
    };
    let mut plans = store::PlanStore::default();
    plans.plans.push(plan.clone());
    let text = serde_json::to_vec(&plans).unwrap();
    std::fs::write(&file, &text).unwrap();
    store::PlanStore::load_from(&file).unwrap();
    put("plans", 0, &text);

    let at = |h: u32, m: u32| format!("2026-12-20T{h:02}:{m:02}:00Z");
    let id = "0123456789abcdef".to_string();
    let mut run = Run::new(id, "w", &plan, &at(10, 0), Some(&at(8, 0))).unwrap();
    run.begin(0, &at(10, 0), &[Position::CH, Position::H3])
        .unwrap();
    run.hold(&at(10, 5));
    run.unhold(&at(10, 7));
    run.end(0, &at(11, 0), Some("take 1")).unwrap();
    run.begin(1, &at(11, 0), &[]).unwrap();
    let text = serde_json::to_vec(&run).unwrap();
    std::fs::write(&file, &text).unwrap();
    store::load_run(&file).unwrap();
    put("run", 1, &text);

    use poise_balance::Kind;
    for kind in [
        Kind::PlainRim,
        Kind::Screws,
        Kind::Nuts,
        Kind::TurningWeights,
    ] {
        let trial = serde_json::json!({
            "format": poise_balance::TRIAL_FORMAT,
            "place_deg": 12.0,
            "act": kind.acts()[0],
            "balance": poise_balance::Balance::new(kind),
        })
        .to_string();
        std::fs::write(dir.join(poise_balance::TRIAL_FILE), &trial).unwrap();
        poise_balance::KeptTrial::read(&dir).unwrap().unwrap();
        put(&format!("trial-{kind:?}"), 2, trial.as_bytes());
    }

    let mut own = calibre_store::UserCalibres::default();
    own.set_wheel("ETA 2824-2", "third wheel", 450.0, Some("n".into()));
    own.set_count("ETA 2824-2", "third", Some(80), Some(10));
    let custom = r#"{"name":"W A","maker":"M","aliases":["z"],"bph":21600,"lift_angle_deg":52.0,
        "escape_teeth":15,"wheels":[{"name":"fourth wheel","period_s":60.0}],"notes":"q"}"#;
    own.put_custom(serde_json::from_str(custom).unwrap());
    put("calibres", 3, &serde_json::to_vec(&own).unwrap());

    let clocks = br#"{"schema":"timegrapher.clocks/2","devices":[{"device":"USB","id":"a",
        "ppm":-20.1,"ppm_sd":0.2,"span_s":3600.0,"measured_utc":"2026-10-10T00:00:00Z","source":"log"}]}"#;
    std::fs::write(&file, clocks).unwrap();
    clockstore::ClockStore::load_from(&file).unwrap();
    put("clocks", 4, clocks);

    let watch = b"id = \"0123456789abcdef\"\nname = \"W\"\ncalibre = \"Rolex 3135\"\n";
    std::fs::write(dir.join(library::WATCH_FILE), watch).unwrap();
    library::Watch::read(&dir).unwrap();
    put("watch", 5, watch);

    let beats = beat_cache::encode(&stored.log, 0.5);
    beat_cache::decode(&beats).unwrap();
    put("beats", 6, &beats);
}

/// A recording cut short after one part, the analysis `stored`.
fn seed_parts(stored: &analysis_take::Stored) {
    let files = analysis_take::files(stored).unwrap();
    let rows = |name: &str, none: &str| -> Vec<u8> {
        let Some((_, zipped)) = files.iter().find(|f| f.0 == name) else {
            return none.into();
        };
        let mut out = Vec::new();
        GzDecoder::new(&zipped[..]).read_to_end(&mut out).unwrap();
        out
    };
    let six = [
        rows(analysis_take::BEATS, ""),
        rows(analysis_take::WINDOWS, ""),
        rows(analysis_take::PROFILES, ""),
        rows(
            analysis_take::CULLED,
            "window,even_unlock_ms,even_drop_ms,odd_unlock_ms,odd_drop_ms\n",
        ),
        rows(
            analysis_take::NOT_APART,
            "kind,index,side,unlock_ms,drop_ms\n",
        ),
        rows(analysis_take::NO_UNLOCK, "window,why\n"),
    ];
    let header = &files
        .iter()
        .find(|f| f.0 == analysis_take::HEADER)
        .unwrap()
        .1;
    let mut header: serde_json::Value = serde_json::from_slice(header).unwrap();
    header["shape"] = serde_json::json!([]);
    // The target puts the sizes and sums right.
    let listed = |rows: usize| serde_json::json!({"rows": rows, "bytes": 0, "sha256": ""});
    let of = |name: &str| listed(header[name].as_u64().unwrap() as usize);
    let lines = |b: &[u8]| listed(b.iter().filter(|c| **c == b'\n').count() - 1);
    let part = serde_json::json!({
        "from_s": 0.0,
        "to_s": 30.0,
        "beats": of("beats"),
        "windows": of("windows"),
        "profiles": of("profiles"),
        "culled": lines(&six[3]),
        "not_apart": lines(&six[4]),
        "no_unlock": lines(&six[5]),
    });
    let list = serde_json::json!({
        "format": timegrapher_core::checkpoint::FORMAT,
        "header": header,
        "parts": [part],
    });
    let mut all = vec![serde_json::to_vec(&list).unwrap()];
    all.extend(six);
    seed("parts", "seed-0", &all.join(common::SPLIT));
}

/// A take of two positions over the target's two sound files, 14 and 11 s
/// at 8 kHz: with a listed pause between them, without, and one file named.
fn seed_take_folder() {
    let two = "bph = 28800\nlift = 52\n\n\
         [[recording]]\nfile = \".\"\nposition = \"DU\"\nclock = \"clock.csv\"\n\
         start_s = 0\nend_s = 14\nsettle_s = 1\n\n\
         [[recording]]\nfile = \".\"\nposition = \"CU\"\nclock = \"clock.csv\"\n\
         start_s = 14\nend_s = 25\nsettle_s = 1\nmasked = [[15.0, 16.0]]\n";
    let one = "lift = 52\n[[recording]]\nfile = \"audio-001.wav\"\nposition = \"DU\"\n";
    for (name, manifest, gap_s) in [
        ("pause", two, 3.5),
        ("straight", two, 0.0),
        ("one", one, 0.0),
    ] {
        let _: Manifest = toml::from_str(manifest).unwrap();
        let mut log = String::from("audio_frames,unix_ns\n");
        for s in 0..=25u64 {
            let late = if s < 14 { 0.0 } else { gap_s };
            let ns = 1_790_000_000_000_000_000 + s * 1_000_000_013 + (late * 1e9) as u64;
            log.push_str(&format!("{},{ns}\n", s * 8_000));
        }
        let breaks = if gap_s > 0.0 {
            serde_json::json!([{"audio_s": 14.0, "frame": 112_000, "gap_s": gap_s}])
        } else {
            serde_json::json!([])
        };
        let record = serde_json::json!({
            "started_utc": "2026-12-20T10:00:00Z",
            "device": "USB",
            "sample_rate": 8_000,
            "segments": ["audio-001.wav", "audio-002.wav"],
            "breaks": breaks,
        });
        let all = [manifest.to_string(), record.to_string(), log].map(String::into_bytes);
        seed("take_folder", name, &all.join(common::SPLIT));
    }
}
