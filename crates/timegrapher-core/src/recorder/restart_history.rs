//! Cross-check the saved break list against independent evidence at restart.

use super::*;
use std::time::Duration;

/// A prompt can be older than the folders on disk. Check the same visible
/// take folders as a library scan, without relying on its cached summaries.
pub(super) fn unique(dir: &Path, link: &PlanLink) -> io::Result<()> {
    let parent = dir
        .parent()
        .ok_or_else(|| io::Error::other("missing takes folder"))?;
    for e in fs::read_dir(parent)? {
        let e = e?;
        let other = e.path();
        if other == dir
            || !e.file_type()?.is_dir()
            || e.file_name().to_string_lossy().starts_with('.')
        {
            continue;
        }
        let path = other.join(take::MANIFEST);
        if !path.try_exists()? {
            continue;
        }
        regular_file(&path)?;
        let text = read_settled(&path)?;
        if toml::from_str::<Manifest>(&text).is_ok_and(|m| m.plan_run.as_ref() == Some(link)) {
            return Err(io::Error::other("another take belongs to this Run Down"));
        }
    }
    Ok(())
}

impl Saved {
    /// A pause or plan restart begins a file. Ordinary live losses can
    /// occur inside a file and are never inferred to be plan cuts.
    pub(super) fn check_boundaries(&self, starts: &[u64], frames: u64) -> io::Result<()> {
        let rate = f64::from(self.info.sample_rate);
        let invalid = || io::Error::other("the take does not match its recorded frames");
        if frames != self.plan_checkpoint.frame
            || (self.duration_s * rate).round() != frames as f64
            || self.breaks.windows(2).any(|w| w[0].frame >= w[1].frame)
            || self.plan_cuts.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(invalid());
        }
        let mut cuts = self.plan_cuts.iter().peekable();
        let start = crate::full_wind::unix_of_utc(&self.started_utc).ok_or_else(invalid)?;
        let end = self
            .plan_checkpoint
            .at
            .duration_since(UNIX_EPOCH)
            .map_err(|_| invalid())?
            .as_secs_f64();
        for b in &self.breaks {
            let first = crate::full_wind::unix_of_utc(&b.utc).ok_or_else(invalid)?;
            if first < start || first > end || b.gap_s.abs() > end - start {
                return Err(invalid());
            }
            if b.frame == 0 || b.frame >= frames || (b.audio_s * rate).round() != b.frame as f64 {
                return Err(invalid());
            }
            let i = starts.partition_point(|&f| f <= b.frame) - 1;
            if b.segment != self.segments[i]
                || (cuts.next_if_eq(&&b.frame).is_some() && starts[i] != b.frame)
            {
                return Err(invalid());
            }
        }
        if cuts.next().is_some() {
            return Err(invalid());
        }
        Ok(())
    }

    /// The clock has the previous last block and the first block back.
    /// Derive the gap from those exact timestamps and actual frame counts.
    /// UTC labels in the run and break list retain only milliseconds.
    pub(super) fn check_gap(
        &self,
        run: &Run,
        marked: bool,
        (end, frame): (SystemTime, u64),
        (at, next): (SystemTime, u64),
    ) -> io::Result<()> {
        let invalid = || io::Error::other("the plan cut disagrees with the clock or run");
        let stopped = utc(end);
        let cut = run.cuts.iter().find(|c| c.at == stopped);
        if !marked && cut.is_none() {
            return Ok(());
        }
        let cut = cut.filter(|_| marked).ok_or_else(invalid)?;
        let i = self
            .breaks
            .binary_search_by_key(&frame, |b| b.frame)
            .map_err(|_| invalid())?;
        let b = &self.breaks[i];
        let block =
            Duration::from_secs_f64((next - frame) as f64 / f64::from(self.info.sample_rate));
        let first = at.checked_sub(block).ok_or_else(invalid)?;
        let gap = first.duration_since(end).map_err(|_| invalid())?;
        if b.utc != utc(first)
            || b.utc < cut.resumed
            || Duration::try_from_secs_f64(b.gap_s).ok() != Some(gap)
        {
            return Err(invalid());
        }
        Ok(())
    }
}
