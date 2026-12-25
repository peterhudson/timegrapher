//! A recording cut short, as its parts keep it (`checkpoint`): the list
//! `partial.json`, then each part's beats, windows, profiles, culled sides,
//! sides not apart and why sides have no unlock, before they are zipped.
#![no_main]
use flate2::{write::GzEncoder, Compression};
use libfuzzer_sys::fuzz_target;
use sha2::{Digest, Sha256};
use std::io::Write;
use timegrapher_core::analysis_take as a;
#[path = "common.rs"]
mod common;

/// The six files of a part: its name in the list, then on disk.
const FILES: [(&str, &str); 6] = [
    ("beats", a::BEATS),
    ("windows", a::WINDOWS),
    ("profiles", a::PROFILES),
    ("culled", a::CULLED),
    ("not_apart", a::NOT_APART),
    ("no_unlock", a::NO_UNLOCK),
];

fuzz_target!(|data: &[u8]| {
    let p = common::parts(data);
    let take = common::scratch("parts");
    let dir = take.join(timegrapher_core::checkpoint::DIR);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut list: Option<serde_json::Value> = serde_json::from_slice(p[0]).ok();
    for (i, six) in p[1..].chunks(FILES.len()).take(3).enumerate() {
        for ((kind, file), rows) in FILES.iter().zip(six) {
            let mut e = GzEncoder::new(Vec::new(), Compression::fast());
            e.write_all(rows).unwrap();
            let zipped = e.finish().unwrap();
            // The list says each file's size and SHA-256, which made-up rows
            // would never meet: put right here, so the rows are read.
            let listed = list
                .as_mut()
                .and_then(|l| l.get_mut("parts")?.get_mut(i)?.get_mut(*kind))
                .and_then(|f| f.as_object_mut());
            if let Some(f) = listed {
                let sum: String = (Sha256::digest(&zipped).iter())
                    .map(|b| format!("{b:02x}"))
                    .collect();
                f.insert("bytes".into(), zipped.len().into());
                f.insert("sha256".into(), sum.into());
            }
            std::fs::write(dir.join(format!("{:04}-{file}", i + 1)), zipped).unwrap();
        }
    }
    let header = list.map_or(p[0].to_vec(), |l| serde_json::to_vec(&l).unwrap());
    std::fs::write(dir.join(timegrapher_core::checkpoint::HEADER), header).unwrap();
    let _ = timegrapher_core::checkpoint::length_s(&take);
    if let Ok(r) = timegrapher_core::checkpoint::read(&take) {
        let log = &r.stored.log;
        let _ = timegrapher_core::session::measure(log, None, 0.0, log.duration_s);
    }
});
