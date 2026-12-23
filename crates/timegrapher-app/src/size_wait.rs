//! A size that waits while a take records into its folder: the watch
//! list's and Settings' Watches Folder's, one rule and one wording.

use crate::watches::Recording;
use std::path::Path;

/// A size and its hover `what` (with its full stop): a dash, the hover
/// saying why, while a bench records a take into `dir` (one of `writing`), of
/// which the library holds only a first write; else `size()` (#2034,
/// #2039; Hugh on #2037). The list and Settings both show it.
pub fn size_or_wait(
    dir: &Path,
    writing: &[Recording],
    what: &str,
    size: impl FnOnce() -> String,
) -> (String, String) {
    match writing.iter().any(|r| r.take.starts_with(dir)) {
        true => (
            "—".into(),
            format!("{what} Its size is given once the take being recorded stops."),
        ),
        false => (size(), what.to_string()),
    }
}
