//! Locks held in the system's temporary folder, one shared rule for every
//! writer that must not run at the same moment as another into one place
//! (#2429, #2744): `record` adding a take to a session file, a clock
//! store being changed, and `long --out` and `session --out` writing a
//! report folder.
//!
//! The lock is a file in the temporary folder named for what it guards,
//! so the guarded folder holds only its own files. It is left in place,
//! empty, and the system lets go of the lock when the holder ends,
//! however it ends. Two writers share a lock only when they see the same
//! temporary folder (`TMPDIR` on Unix).

use std::fs;
use std::path::Path;

/// The lock named `timegrapher-{kind}-{hex}.lock`, `hex` from a SHA-256 of
/// `key`, held until the file returned is dropped: this waits while
/// another holds it.
pub fn hold(kind: &str, key: &[u8]) -> Result<fs::File, String> {
    use sha2::{Digest, Sha256};
    let hex: String = Sha256::digest(key)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let l = std::env::temp_dir().join(format!("timegrapher-{kind}-{hex}.lock"));
    fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&l)
        .and_then(|f| f.lock().map(|()| f))
        .map_err(|e| format!("{}: {e}", l.display()))
}

/// [`hold`] for the store file `p`, creating its folder: keyed by the
/// folder's full path and the file's name, so the folder holds only its
/// own files and two names for one folder take one lock. The clock store
/// and the stand store each read, change and write their file under it.
pub(crate) fn file(kind: &str, p: &Path) -> Result<fs::File, String> {
    let dir = match p.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(d) => d,
        None => Path::new("."),
    };
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let dir = fs::canonicalize(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut key = dir.as_os_str().as_encoded_bytes().to_vec();
    key.push(0);
    key.extend_from_slice(p.file_name().unwrap_or_default().as_encoded_bytes());
    hold(kind, &key)
}

/// [`hold`] for the folder `dir`, which must be there: keyed by its full
/// path, so two names for one folder take one lock.
pub fn folder(kind: &str, dir: &Path) -> Result<fs::File, String> {
    let dir = fs::canonicalize(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    hold(kind, dir.as_os_str().as_encoded_bytes())
}

/// The lock a writer of the report folder `dir` (`long --out`,
/// `session --out`) holds from its first file to its last, creating the
/// folder. Two runs into one folder at once write one after the other,
/// so the folder holds one run's files whole, never a mix (#2744).
pub fn out_folder(dir: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    folder("out", dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_lock_waits_for_its_holder_and_two_names_share_it() {
        let base = std::env::temp_dir().join(format!("otg-temp-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let dir = base.join("out");
        let held = out_folder(&dir).unwrap();
        let other = base.join(".").join("out");
        let (tx, rx) = std::sync::mpsc::channel();
        let t = std::thread::spawn(move || {
            let _l = out_folder(&other).unwrap();
            tx.send(()).unwrap();
        });
        let waited = rx.recv_timeout(std::time::Duration::from_millis(300));
        assert!(
            waited.is_err(),
            "a second holder got the lock while it was held"
        );
        drop(held);
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        t.join().unwrap();
        let _ = fs::remove_dir_all(&base);
    }
}
