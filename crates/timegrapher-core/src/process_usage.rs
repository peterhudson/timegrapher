//! What this process costs the computer, as a soak run notes it (#1862
//! acceptance 3, #1678): CPU time, peak memory and memory in use.
//!
//! CPU time and peak memory are read on Unix (`getrusage`), memory in use
//! on Linux only (`/proc/self/statm`); elsewhere they are left out.

/// What the process has cost so far, where the system says.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    /// CPU seconds, user and system, since the process started.
    pub cpu_s: Option<f64>,
    /// The most memory the process has held, bytes.
    pub peak_bytes: Option<u64>,
    /// The memory the process holds now, bytes.
    pub rss_bytes: Option<u64>,
}

impl Usage {
    /// Cores' worth of CPU over `run_s` seconds: the CPU seconds spent in
    /// them over the seconds that passed.
    pub fn share(&self, run_s: f64) -> Option<f64> {
        self.cpu_s.map(|c| c / run_s.max(f64::EPSILON))
    }
}

/// The process's [`Usage`] now.
pub fn usage() -> Usage {
    let (cpu_s, peak_bytes) = cpu_and_peak();
    Usage {
        cpu_s,
        peak_bytes,
        rss_bytes: rss(),
    }
}

#[cfg(unix)]
fn cpu_and_peak() -> (Option<f64>, Option<u64>) {
    // SAFETY: getrusage only writes the struct it is given.
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } != 0 {
        return (None, None);
    }
    let secs = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    // Kilobytes on Linux, bytes on macOS.
    let unit = if cfg!(target_os = "macos") { 1 } else { 1024 };
    (
        Some(secs(u.ru_utime) + secs(u.ru_stime)),
        Some(u.ru_maxrss as u64 * unit),
    )
}

#[cfg(not(unix))]
fn cpu_and_peak() -> (Option<f64>, Option<u64>) {
    (None, None)
}

/// The process's memory in use, bytes: Linux only.
fn rss() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    #[cfg(unix)]
    // SAFETY: sysconf reads a constant of the system.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    #[cfg(not(unix))]
    let page = 4096;
    Some(pages * page)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On Linux every figure is read, in bytes: memory in use is more than
    /// a test process can hold in pages alone, and no more than the peak
    /// (as the system rounds it, within a page).
    #[test]
    #[cfg(target_os = "linux")]
    fn linux_reads_every_figure() {
        let u = usage();
        assert!(u.cpu_s.is_some_and(|s| s > 0.0), "{u:?}");
        let (rss, peak) = (u.rss_bytes.unwrap(), u.peak_bytes.unwrap());
        // SAFETY: sysconf reads a constant of the system.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
        assert!(rss > 1 << 20, "{u:?}");
        assert!(rss <= peak + page, "{u:?}");
    }

    /// The share is CPU seconds over the seconds run.
    #[test]
    fn the_share_is_cpu_over_time() {
        let u = Usage {
            cpu_s: Some(3.0),
            ..Default::default()
        };
        assert_eq!(u.share(2.0), Some(1.5));
        assert_eq!(Usage::default().share(2.0), None);
    }
}
