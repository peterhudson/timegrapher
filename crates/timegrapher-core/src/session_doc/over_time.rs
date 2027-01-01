//! The rate and the amplitude through a take, for a chart: what each of its
//! readings is taken from, one value after another on the take's own time.

use super::entries::{open, stream_config, Ctx};
use crate::clean::{counted, Cuts};
use crate::measure::RATE_WINDOW_S;
use crate::session::{with_holes, Reading};
use crate::take::{self, EntryError, EntryRead};

/// A value read from one window of the sound, from `from_s` to `to_s` of
/// true time since the take began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowValue {
    pub from_s: f64,
    pub to_s: f64,
    pub value: f64,
}

/// What one reading is taken from, in time order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OverTime {
    /// The stretch it measured.
    pub from_s: f64,
    pub to_s: f64,
    /// Its rate every 10 s ([`RATE_WINDOW_S`]), s/d; none where the reading
    /// gives no rate.
    pub rate: Vec<WindowValue>,
    /// Its amplitude windows, degrees; none where the reading gives no
    /// amplitude.
    pub amplitude: Vec<WindowValue>,
}

/// The rates and amplitudes each of `readings` is taken from, one for each,
/// `readings` being what the take `c` gave ([`super::read_entries`]) and not
/// a run the stand turned. The sound is read once for both, but for a take
/// of one entry ([`take::OpenedOnce`]).
pub fn over_time(c: &Ctx, readings: &[Reading]) -> Result<Vec<OverTime>, String> {
    let (stream, _) = stream_config(c)?;
    let settings = take::EntrySettings {
        stream,
        card_clock: c.card_clock,
        settle_s: c.o.settle,
    };
    let mut all: Vec<OverTime> = Vec::new();
    // Recordings follow one another, as a take read whole joins them.
    let (mut file, mut began_s, mut ends_s) = (None, 0.0, 0.0);
    for e in c.m.recordings.iter().filter(|e| !take::reads_nothing(e)) {
        let read = match take::measure_opened(open(e, c, &settings)?, c.m, e, &settings) {
            Ok(read) => read,
            Err(EntryError::NoReading(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        if file != Some(&e.file) {
            (file, began_s) = (Some(&e.file), ends_s);
        }
        ends_s = began_s + cuts(&read).true_time(read.log.duration_s);
        all.push(of(&read, began_s));
    }
    debug_assert_eq!(all.len(), readings.len());
    Ok(all)
}

/// What `read` leaves out of its reading: its breaks, its masks and any
/// other watch heard ([`crate::session::measure_from_lead`]).
fn cuts(read: &EntryRead) -> Cuts<'_> {
    let others = crate::other_rate::spans(&read.log.other_rates);
    let masked = with_holes(&read.masked, &others);
    Cuts::new(read.clock.as_ref(), &read.breaks, &masked)
}

/// `read`'s, its recording beginning `began_s` into the take.
fn of(read: &EntryRead, began_s: f64) -> OverTime {
    let (log, m) = (&read.log, &read.measurement);
    let cuts = cuts(read);
    let at = |from: f64, to: f64, value: f64| WindowValue {
        from_s: began_s + from,
        to_s: began_s + to,
        value,
    };
    let (from_s, to_s) = (cuts.true_time(m.start_s), cuts.true_time(m.end_s));
    let mut rate = Vec::new();
    if m.rate_s_per_day.is_some() {
        let inside = |t: f64| t >= m.start_s && t < m.end_s;
        let own: Vec<_> = (log.beats.iter().filter(|b| inside(b.time)).copied()).collect();
        let beats = cuts.beats(&own);
        let part = crate::session::window_part_s(&log.amplitude_windows);
        let r = RATE_WINDOW_S;
        let windows = cuts.windows(&beats, log.bph, from_s, to_s, r, r, part);
        let windows = counted(windows, &beats);
        let value = |w: &crate::timing::WindowFit| at(w.start_s, w.end_s, w.fit.rate_s_per_day);
        rate = windows.iter().map(value).collect();
    }
    let mut amplitude = Vec::new();
    if m.amplitude_deg.is_some() {
        // None that reaches into the time between two positions.
        let inside = (log.amplitude_windows.iter())
            .filter(|w| w.start_s >= m.start_s && w.end_s <= m.end_s)
            .filter(|w| cuts.clear(cuts.true_time(w.start_s), cuts.true_time(w.end_s)));
        let value = |w: &crate::amplitude::AmplitudeWindow| {
            let (from, to) = (cuts.true_time(w.start_s), cuts.true_time(w.end_s));
            Some(at(from, to, w.mean()?))
        };
        amplitude = inside.filter_map(value).collect();
    }
    OverTime {
        from_s: began_s + from_s,
        to_s: began_s + to_s,
        rate,
        amplitude,
    }
}
