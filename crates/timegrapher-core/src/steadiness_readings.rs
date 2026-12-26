//! The readings the steadiness tests read, and the isochronism read from
//! them: shared by [`super::check`] and [`isochronism_alone`], so a pane
//! that shows only the isochronism reads it as the whole check does,
//! without the long-run analysis and the tests (#1830).

use super::*;

/// The tests' settings as the panes run them: they name only cycles that
/// meet Holm's (#659); the report states the setting it ran with.
pub(super) fn pane_config(cfg: &Config) -> Config {
    Config {
        acf_alone: false,
        ..cfg.clone()
    }
}

/// The series the tests read, on the take's one tiling (#636).
pub(super) struct SeriesReadings {
    pub(super) wins: Vec<timing::WindowFit>,
    pub(super) rate_grid: Grid,
    pub(super) amp_grid: Grid,
    pub(super) be_grid: Grid,
    pub(super) selected_be: crate::session::BeatErrorSelection,
    pub(super) amp_readings: Grid,
    pub(super) be_readings: Grid,
    pub(super) amp_paired: Grid,
    pub(super) amp_noise: Vec<f64>,
}

/// The rate's readings of `r` seconds and the amplitude and beat error
/// windows, cut at `breaks`, on `clock` when there is one.
pub(super) fn series_readings(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[crate::breaks::Break],
    r: f64,
) -> SeriesReadings {
    let wins = rate_windows(log, clock, breaks, r);
    let rate_grid = rate_grid(&wins, r);
    let amp_grid = windows_grid(log, clock, breaks, &|w| w.mean());
    let (be_grid, selected_be) = beat_error::grid(log, clock, breaks, None);
    // The tests read every series at the rate's reading length: the
    // amplitude and beat error windows are averaged into the rate's
    // readings, so one reading means the same time for all three. The
    // short windows are kept for finding cycles.
    let [amp_readings, be_readings] = into_readings(&rate_grid, &amp_grid, &be_grid, r);
    let (amp_paired, amp_noise) = pairing_readings(&amp_grid, &amp_readings);
    SeriesReadings {
        wins,
        rate_grid,
        amp_grid,
        be_grid,
        selected_be,
        amp_readings,
        be_readings,
        amp_paired,
        amp_noise,
    }
}

impl SeriesReadings {
    /// The readings the long-run report's verdict leaves (#2355, #2404),
    /// each grid [`LongReport::judge`]d: none of the rate where it gives
    /// no rate in s/d, and none at all where the take's whole reading
    /// finds no regular beat. The rate's windows go with its grid (the
    /// rate's two-state samples), and the beat error's source with its
    /// grid. The amplitude's pairing noise is kept: only the rate's
    /// readings read it.
    pub(super) fn judged(mut self, long: &LongReport) -> Self {
        long.judge(SeriesKind::Rate, &mut self.rate_grid);
        for g in [
            &mut self.amp_grid,
            &mut self.amp_readings,
            &mut self.amp_paired,
        ] {
            long.judge(SeriesKind::Amplitude, g);
        }
        for g in [&mut self.be_grid, &mut self.be_readings] {
            long.judge(SeriesKind::BeatError, g);
        }
        if long.withholds(SeriesKind::Rate) {
            self.wins.clear();
        }
        if long.withholds(SeriesKind::BeatError) {
            self.selected_be = crate::session::BeatErrorSelection {
                beat_error_source: None,
                beat_error_sources: Default::default(),
                values: Vec::new(),
                counted: self.selected_be.counted,
                turned: false,
            };
        }
        self
    }
}

/// Why a take has no isochronism curve (#2769). The curve needs
/// [`ISO_MIN_BINS`] steps of [`ISO_BIN_DEG`] of amplitude holding
/// [`ISO_MIN_READINGS`] readings each; a take misses that either because
/// its readings are too few for the steps its amplitude spread over, or
/// because its amplitude stayed within fewer steps than the curve needs.
/// Core's words for each are [`crate::steady_views::iso_missing`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IsoShort {
    /// Too few readings: `readings` with both a rate and an amplitude
    /// (under [`ISO_MIN_BINS`] times [`ISO_MIN_READINGS`], or spread so
    /// thin that only `full_steps` steps hold enough).
    Short { readings: usize, full_steps: usize },
    /// Readings enough, but the amplitude (2% to 98% of its readings)
    /// stayed within fewer than [`ISO_MIN_BINS`] steps.
    Still { from_deg: f64, to_deg: f64 },
}

/// Which [`IsoShort`] stopped a curve with `readings` paired readings,
/// `full_steps` steps holding enough, the amplitude spanning `lo` to `hi`:
/// with readings enough and an amplitude across fewer than
/// [`ISO_MIN_BINS`] steps, more readings would fill no more steps.
pub(super) fn short_of(readings: usize, full_steps: usize, lo: f64, hi: f64) -> IsoShort {
    let spanned = amplitude_steps(lo, hi).count();
    let enough = readings >= ISO_MIN_BINS * ISO_MIN_READINGS;
    if enough && spanned < ISO_MIN_BINS {
        IsoShort::Still {
            from_deg: lo,
            to_deg: hi,
        }
    } else {
        IsoShort::Short {
            readings,
            full_steps,
        }
    }
}

/// The isochronism curve, or which gate stopped it.
pub type IsoRead = Result<IsochronismCurve, IsoShort>;

/// An [`IsoRead`] in JSON as the curve, or null: the reason is core's
/// words ([`crate::steady_views::iso_missing`]), not a schema field.
pub(super) fn curve_or_null<S: serde::Serializer>(r: &IsoRead, s: S) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&r.as_ref().ok(), s)
}

/// The isochronism curve and its walk over time, from the readings `s`.
pub(super) fn isochronism_of(
    s: &SeriesReadings,
    cfg: &Config,
) -> (IsoRead, Option<crate::walk::IsochronismWalk>) {
    (
        isochronism_curve(&s.rate_grid, &s.amp_paired, &s.amp_noise, cfg),
        crate::walk::walk(&s.rate_grid, &s.amp_grid, cfg.wind_h).map(|w| w.on_take(cfg)),
    )
}

/// The isochronism [`super::check`] gives (its `isochronism` and `walk`),
/// read without the long-run analysis or the tests: `breaks` are the cuts
/// the long-run analysis would be given.
pub fn isochronism_alone(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[crate::breaks::Break],
    cfg: &Config,
) -> (IsoRead, Option<crate::walk::IsochronismWalk>) {
    let cfg = &pane_config(cfg);
    isochronism_of(
        &series_readings(log, clock, breaks, cfg.rate_reading_s),
        cfg,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 s readings of `y`.
    fn grid(y: Vec<f64>) -> Grid {
        Grid {
            t0: 0.0,
            step: 10.0,
            y,
        }
    }

    /// No curve says why (#2769): a take whose readings are too few for the
    /// steps its amplitude spread over is too short, however far its
    /// amplitude moved; one with readings enough in fewer steps than needed
    /// has an amplitude that has not moved enough. Each at its edge.
    #[test]
    fn no_isochronism_curve_says_why() {
        let need = ISO_MIN_BINS * ISO_MIN_READINGS;
        let read = |amp: Vec<f64>| {
            let n = amp.len();
            let rate: Vec<f64> = (0..n).map(|i| 5.0 + 0.1 * (i % 3) as f64).collect();
            isochronism_curve(&grid(rate), &grid(amp), &vec![1.0; n], &Config::default())
        };
        // `each` readings in each of `k` steps of 2° side by side.
        let steps = |k: usize, each: usize| -> Vec<f64> {
            (0..k * each)
                .map(|i| 220.5 + ISO_BIN_DEG * (i % k) as f64)
                .collect()
        };
        assert!(read(steps(ISO_MIN_BINS, ISO_MIN_READINGS)).is_ok());
        // One reading fewer: too short, though the amplitude moved.
        let mut short = steps(ISO_MIN_BINS, ISO_MIN_READINGS);
        short.pop();
        let readings = need - 1;
        let full_steps = ISO_MIN_BINS - 1;
        let want = IsoShort::Short {
            readings,
            full_steps,
        };
        assert_eq!(read(short).unwrap_err(), want);
        // The corpus take on #2769: twice the readings needed, spread over
        // 15 steps, none holding 10: too short, not too still.
        let wide = steps(15, 4);
        assert!(wide.len() >= need);
        let want = IsoShort::Short {
            readings: wide.len(),
            full_steps: 0,
        };
        assert_eq!(read(wide).unwrap_err(), want);
        // Readings enough across exactly the steps needed, too few in
        // one of them: too short, not too still (Vernon 165).
        let mut three: Vec<f64> = steps(ISO_MIN_BINS - 1, 2 * ISO_MIN_READINGS);
        three.extend([220.5 + ISO_BIN_DEG * (ISO_MIN_BINS - 1) as f64; 5]);
        let want = IsoShort::Short {
            readings: three.len(),
            full_steps: ISO_MIN_BINS - 1,
        };
        assert_eq!(read(three).unwrap_err(), want);
        // Exactly the readings needed, in one step fewer than needed: too
        // still, with the amplitude's 2% to 98% span as the bins read it.
        let narrow = steps(ISO_MIN_BINS - 1, need / (ISO_MIN_BINS - 1));
        assert_eq!(narrow.len(), need);
        let mut sorted = narrow.clone();
        sorted.sort_by(f64::total_cmp);
        let span = (quantile(&sorted, 0.02), quantile(&sorted, 0.98));
        let IsoShort::Still { from_deg, to_deg } = read(narrow).unwrap_err() else {
            panic!("not still");
        };
        assert_eq!((from_deg, to_deg), span);
        assert!(from_deg < to_deg, "{from_deg} to {to_deg}");
        // Too few readings in too few steps reads as too short: the gate on
        // the readings comes first.
        let few = steps(ISO_MIN_BINS - 1, ISO_MIN_READINGS);
        assert!(matches!(read(few).unwrap_err(), IsoShort::Short { .. }));
        // No readings with an amplitude at all.
        let none = read(vec![f64::NAN; need]).unwrap_err();
        let want = IsoShort::Short {
            readings: 0,
            full_steps: 0,
        };
        assert_eq!(none, want);
    }
}
