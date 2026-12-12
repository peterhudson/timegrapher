//! Reading `APPROVED.toml` and hashing the model's sources (spec section
//! 6): the owner's sign-off is checked by CI, so a model change can't
//! merge without the file changing in the same PR, where a gate sees it.
//! Native builds only: it reads the crate's own files.

use std::path::Path;

use crate::sha256::Sha256;

/// The files whose bytes are the model: the manifest (the libm pin), the
/// clippy rules, and every source file, by path, in order.
pub fn sources(dir: &Path) -> Vec<String> {
    let mut out = vec!["Cargo.toml".to_string(), "clippy.toml".to_string()];
    let mut src: Vec<String> = std::fs::read_dir(dir.join("src"))
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| format!("src/{}", e.file_name().to_string_lossy()))
                .collect()
        })
        .unwrap_or_default();
    src.sort();
    out.extend(src);
    out
}

/// The SHA-256 over every source file's path and bytes, in order.
pub fn sources_hash(dir: &Path) -> String {
    let mut h = Sha256::new();
    for f in sources(dir) {
        let bytes = std::fs::read(dir.join(&f)).unwrap_or_default();
        h.update(f.as_bytes());
        h.update(&[0]);
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    h.hex()
}

/// The exact libm version the manifest pins (`=x.y.z`), or "" if it isn't
/// pinned exactly.
pub fn libm_pin(dir: &Path) -> String {
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    (manifest.lines())
        .find_map(|l| {
            l.trim()
                .strip_prefix("libm = \"=")?
                .strip_suffix('"')
                .map(str::to_string)
        })
        .unwrap_or_default()
}

/// A `key = "value"` or `key = [ "a", "b" ]` entry of `section` in a small
/// TOML file such as `APPROVED.toml`.
pub fn entry(toml: &str, section: &str, key: &str) -> Vec<String> {
    let mut in_section = false;
    let mut out = Vec::new();
    let mut in_list = false;
    for line in toml.lines() {
        let l = line.trim();
        if l.starts_with('#') || l.is_empty() {
            continue;
        }
        if l.starts_with('[') && !in_list {
            in_section = l == format!("[{section}]");
            continue;
        }
        if !in_section {
            continue;
        }
        if in_list {
            if l == "]" {
                return out;
            }
            out.push(l.trim_end_matches(',').trim_matches('"').to_string());
            continue;
        }
        if let Some(rest) = l
            .strip_prefix(key)
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('='))
        {
            let v = rest.trim();
            if v == "[" {
                in_list = true;
            } else {
                return vec![v.trim_matches('"').to_string()];
            }
        }
    }
    out
}
