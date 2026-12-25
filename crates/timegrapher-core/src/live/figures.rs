//! The window figures of a live reading: its amplitude and unlock beat
//! error, each from its own 2 s windows or, where too few of them gave it,
//! from the last minute's.

use crate::amplitude::AmplitudeWindow;
use crate::confidence::{self, Coverage, NoPm};
use crate::measure::AmplitudeNotFound;
use crate::session::{floor_figures, window_figures, WindowFigures};

/// The amplitude windows of a live stretch from `from_s`, and the 2 s
/// cells they are counted against ([`crate::session::window_cells`]).
#[derive(Debug, Clone)]
pub(super) struct WindowsHeld<'a> {
    pub wins: Vec<&'a AmplitudeWindow>,
    pub cells: usize,
    /// Never before the first sound.
    pub from_s: f64,
}

/// A live reading's window figures, and the windows they are read from.
#[derive(Debug, Clone)]
pub(super) struct LiveFigures<'a> {
    pub figures: WindowFigures,
    /// The reading's own windows.
    pub own: WindowsHeld<'a>,
    /// The last minute's, where a figure asked for them.
    minute: Option<WindowsHeld<'a>>,
    /// Whether the amplitude, and the unlock beat error, are read from
    /// `minute` where there is one.
    from_minute: (bool, bool),
}

impl<'a> LiveFigures<'a> {
    /// Each of `figures`, read from a live reading's `own` windows, where
    /// 60% of them or more gave it ([`Coverage::is_thin`]). A figure found
    /// in fewer is read from the last `minute`'s instead, or from its own
    /// where they reach as far back, and not given where fewer than
    /// [`confidence::MIN_VALUES`] or a tenth of those gave it (Norm
    /// on #3977 and #3817): in a noisy take a false edge is found now and
    /// then, and in a few windows it is the median.
    pub fn of(
        figures: WindowFigures,
        own: WindowsHeld<'a>,
        minute: impl FnOnce() -> WindowsHeld<'a>,
    ) -> Self {
        type Gave = fn(&AmplitudeWindow) -> bool;
        let mean: Gave = |w| w.mean().is_some();
        let even: Gave = |w| w.even_deg.is_some();
        let odd: Gave = |w| w.odd_deg.is_some();
        let unlock: Gave = |w| w.beat_error_unlock_ms.is_some();
        let count = |h: &WindowsHeld, f: Gave| h.wins.iter().filter(|w| f(w)).count();
        let thin = |f: Gave| {
            let windows_used = count(&own, f);
            let windows_in_span = own.cells;
            Coverage {
                windows_used,
                windows_in_span,
            }
            .is_thin()
        };
        let minute = [mean, even, odd, unlock]
            .into_iter()
            .any(thin)
            .then(minute)
            .filter(|m| m.from_s < own.from_s);
        let held = minute.as_ref().unwrap_or(&own);
        // The latest run holds no cut, so its sign does not turn.
        let wide = floor_figures(window_figures(&held.wins, false), &held.wins, held.cells);
        let pick = |f: Gave, figure: fn(&WindowFigures) -> Option<f64>| {
            if thin(f) {
                figure(&wide).filter(|_| count(held, f) >= confidence::MIN_VALUES)
            } else {
                figure(&figures)
            }
        };
        let why = if thin(unlock) { wide } else { figures };
        let figures = WindowFigures {
            amplitude_deg: pick(mean, |w| w.amplitude_deg),
            amplitude_even_deg: pick(even, |w| w.amplitude_even_deg),
            amplitude_odd_deg: pick(odd, |w| w.amplitude_odd_deg),
            beat_error_unlock_ms: pick(unlock, |w| w.beat_error_unlock_ms),
            ..why
        };
        let from_minute = (thin(mean), thin(unlock));
        Self {
            figures,
            own,
            minute,
            from_minute,
        }
    }

    fn held(&self, minute: bool) -> &WindowsHeld<'a> {
        self.minute.as_ref().filter(|_| minute).unwrap_or(&self.own)
    }

    /// The windows the amplitude is read from.
    pub fn amplitude(&self) -> &WindowsHeld<'a> {
        self.held(self.from_minute.0)
    }

    /// The ± of the amplitude and of the unlock beat error, each from the
    /// windows its figure is read from, or why there is none.
    pub fn pms(&self, take: &[&AmplitudeWindow]) -> (Result<f64, NoPm>, Result<f64, NoPm>) {
        let amplitude = self.amplitude().wins.iter().copied();
        let unlock = self.held(self.from_minute.1).wins.iter().copied();
        (
            confidence::amplitude_windows_se_or_why(amplitude, take, |w| w.mean()),
            confidence::beat_error_se_or_why(unlock, take, false),
        )
    }

    fn over_s(&self, from_minute: bool, end_s: f64) -> Option<f64> {
        let minute = self.minute.as_ref().filter(|_| from_minute)?;
        Some(end_s - minute.from_s)
    }

    /// How long the amplitude is read over up to `end_s`, where that is
    /// longer than the reading's own time.
    pub fn amplitude_over_s(&self, end_s: f64) -> Option<f64> {
        self.over_s(self.from_minute.0, end_s)
    }

    /// How few windows found the amplitude, where it isn't given.
    pub fn amplitude_not_found(&self, end_s: f64) -> Option<AmplitudeNotFound> {
        let of = self.amplitude();
        (self.figures.amplitude_deg.is_none() && of.cells > 0).then(|| AmplitudeNotFound {
            found: of.wins.iter().filter(|w| w.mean().is_some()).count(),
            cells: of.cells,
            over_s: end_s - of.from_s,
        })
    }

    /// [`Self::amplitude_over_s`] for the unlock beat error.
    pub fn unlock_over_s(&self, end_s: f64) -> Option<f64> {
        self.over_s(self.from_minute.1, end_s)
    }
}
