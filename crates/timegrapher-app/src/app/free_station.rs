//! Starting a take on a free station from Watches (#1862, M9).
//!
//! The Watches view's pick is the bench on show's. While that bench
//! listens, a watch picked in the list is picked on a free station
//! instead, so its New Take can start there; New Take pressed with the
//! bench on show busy, or on a take's own tab, starts on the first free
//! station. With several stations, Power Reserve Test asks which free
//! station to use, then opens that station's tab.
//!
//! A station is free when its bench neither listens nor reads a take and
//! it has a microphone picked (the bench on show's may listen to the
//! System Default). One app-wide order: the
//! bench on show's station, then the stations with a tab in tab order,
//! then the rest in station order.

use super::*;

/// Why New Take is greyed with several stations and none free.
pub(super) const EVERY_STATION_BUSY: &str =
    "No station is free. Stop a take, or pick a microphone in +.";

/// The Power Reserve Test's question, over its list of stations.
pub(super) const WHICH_STATION: &str = "Which station?";

/// One station in the Power Reserve Test's question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StationRow {
    /// Where the station sits in the list.
    pub(super) station: usize,
    /// Its name as shown.
    pub(super) title: String,
    /// Its microphone, as its menu names it.
    pub(super) mic: String,
    /// Why it can't take the test now, if it can't: the row is greyed.
    pub(super) busy: Option<String>,
}

impl TimegrapherApp {
    /// The bench listening for station `s`, in tab order, if it has one.
    fn tab_of_station(&self, s: usize) -> Option<usize> {
        (0..self.bench_count()).find(|&i| self.bench_at(i).listens_for(s))
    }

    /// Why station `s` can't take a new take now, if it can't: its bench
    /// listens or reads a take, or it has no microphone picked (its menu
    /// asks for one), tab or not. The bench on show's station listens to
    /// the System Default with none picked, as it always has.
    pub(super) fn station_busy(&self, s: usize) -> Option<String> {
        let title = self.station_title(s);
        match self.tab_of_station(s).map(|i| self.bench_at(i)) {
            Some(b) if b.running() => Some(format!("{title} is listening.")),
            Some(b) if b.recording.batch.is_some() => Some(format!("{title} is reading a take.")),
            _ if self.shown_station() != Some(s) && self.mic_label(s) == stations::CHOOSE_MIC => {
                Some(format!(
                    "{title} has no microphone. Pick one in Settings › Stations."
                ))
            }
            _ => None,
        }
    }

    /// The free stations ([`Self::station_busy`] is None), the bench on
    /// show's first, then those with a tab in tab order, then the rest in
    /// station order.
    pub(super) fn free_stations(&self) -> Vec<usize> {
        let tabbed = (0..self.bench_count())
            .filter(|&i| i != self.shown_at)
            .map(|i| self.bench_at(i))
            .filter(|b| !b.take_only)
            .map(|b| b.station);
        let rest = (0..self.stations.len()).filter(|&s| self.tab_of_station(s).is_none());
        let mut order: Vec<usize> = self.shown_station().into_iter().collect();
        order.extend(tabbed.chain(rest));
        order.retain(|&s| self.station_busy(s).is_none());
        order
    }

    /// Show station `s`'s bench, adding its tab first if it has none. The
    /// view stays as it is.
    fn show_station(&mut self, s: usize) {
        if let Some(i) = self.tab_of_station(s).or_else(|| self.add_bench(s)) {
            self.show_bench(i);
        }
    }

    /// A watch, or Unsorted Takes, picked in the Watches list while the
    /// bench on show listens: the first free station's bench shows, to
    /// pick it on. Returns whether one did; with none free the pick is
    /// refused as before.
    pub(super) fn pick_on_free_station(&mut self) -> bool {
        if !self.running() {
            return false;
        }
        let Some(&s) = self.free_stations().first() else {
            return false;
        };
        self.show_station(s);
        true
    }

    /// The station whose bench listens to the watch `id`.
    fn listening_to(&self, id: &str) -> Option<usize> {
        (0..self.bench_count())
            .map(|i| (i, self.bench_at(i)))
            .filter(|(_, b)| b.running() && !b.take_only)
            .find(|(i, b)| {
                let picked = match *i == self.shown_at {
                    true => self.watches_view.watch_open.as_deref(),
                    false => b.picked.watch.as_deref(),
                };
                picked == Some(id)
            })
            .map(|(_, b)| b.station)
    }

    /// Why New Take's buttons are greyed, said beside its title. With no
    /// station free: on a take's own tab, its refusal, which points to +;
    /// with one station, the Bench's busy words; else that every station
    /// is busy. Then a watch some station already listens to.
    pub(super) fn new_take_why(&self) -> Option<String> {
        if self.free_stations().is_empty() {
            let why = self
                .mic_refused()
                .or_else(|| {
                    (self.stations.len() < 2)
                        .then(|| self.watches_busy())
                        .flatten()
                })
                .unwrap_or(EVERY_STATION_BUSY);
            return Some(why.to_string());
        }
        let id = self.watches_view.watch_open.as_deref()?;
        self.listening_to(id)
            .map(|s| format!("{} is listening to this watch.", self.station_title(s)))
    }

    /// With several stations, the station New Take starts on, said beside
    /// its title: its name and microphone.
    pub(super) fn new_take_on_words(&self) -> Option<String> {
        if self.stations.len() < 2 {
            return None;
        }
        let s = *self.free_stations().first()?;
        Some(format!(
            "On {} · {}",
            self.station_title(s),
            self.mic_label(s)
        ))
    }

    /// Whether Power Reserve Test asks which station: there are several.
    pub(super) fn reserve_asks(&self) -> bool {
        self.stations.len() > 1
    }

    /// The Power Reserve Test's question: each station in station order,
    /// named with its microphone, greyed with why where it isn't free.
    pub(super) fn station_rows(&self) -> Vec<StationRow> {
        (0..self.stations.len())
            .map(|s| StationRow {
                station: s,
                title: self.station_title(s),
                mic: self.mic_label(s),
                busy: self.station_busy(s),
            })
            .collect()
    }

    /// New Take's `kind` pressed in the Watches view, on station `s`, or
    /// the first free one: that station's bench shows, with the watch
    /// picked on it, then the take starts as the Bench's New Take starts
    /// it. Picking the watch there may ask first about that bench's take;
    /// the take waits for another press.
    pub(super) fn new_take_on(&mut self, kind: NewTake, s: Option<usize>) {
        let Some(s) = s.or_else(|| self.free_stations().first().copied()) else {
            // None free: a take's own tab says why, as every way to
            // listen does there.
            self.refuse_mic();
            return;
        };
        if self.station_busy(s).is_some() {
            return;
        }
        if self.shown_station() != Some(s) {
            let p = self.watches_view.picked();
            self.show_station(s);
            // Nothing picked (no watch, not Unsorted) leaves the
            // station's own pick.
            let any = p.watch.is_some() || p.unsorted;
            if any && !self.watches_view.is_picked(&p) {
                match &p.watch {
                    Some(id) => self.pick_watch(id),
                    None => self.pick_unsorted(),
                }
                if !self.watches_view.is_picked(&p) {
                    return;
                }
            }
        }
        self.watches_view.view = View::Bench;
        self.new_take(kind, false);
    }
}

/// The Power Reserve Test's question as a menu: each station's row,
/// greyed with why where it isn't free. Returns the station picked.
pub(super) fn station_menu(ui: &mut egui::Ui, rows: &[StationRow]) -> Option<usize> {
    ui.weak(WHICH_STATION);
    let mut picked = None;
    for row in rows {
        let label = format!("{} · {}", row.title, row.mic);
        let r = ui.add_enabled(row.busy.is_none(), egui::Button::new(label));
        let r = match &row.busy {
            None => r.on_hover_text(format!(
                "Open {}'s tab and set the Power Reserve Test up there",
                row.title
            )),
            Some(why) => r.on_disabled_hover_text(why),
        };
        if r.clicked() {
            picked = Some(row.station);
        }
    }
    picked
}
