//! A stand-in for the `timegrapher` program that the MCP server starts: a
//! shell script, or on Windows a batch file, so the tests of a started
//! command run on every system without building the command line.

use std::path::{Path, PathBuf};

/// Where the double `name` in `dir` is.
pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(if cfg!(windows) {
        format!("{name}.cmd")
    } else {
        name.to_string()
    })
}

/// Writes the double `name` in `dir`: `sh` is its shell script, `batch` its
/// batch file, which ends with a plain `exit N` so that the exit code is
/// the started process's own.
pub fn write(dir: &Path, name: &str, sh: &str, batch: &str) -> PathBuf {
    let cli = path(dir, name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = batch;
        std::fs::write(&cli, sh).unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(windows)]
    {
        let _ = sh;
        // `goto` can miss its label in a batch file with bare line feeds.
        std::fs::write(&cli, batch.replace('\n', "\r\n")).unwrap();
    }
    cli
}
