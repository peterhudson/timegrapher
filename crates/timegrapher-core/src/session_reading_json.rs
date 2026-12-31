//! How a session reading is written: its fields in order, its `bph` the
//! rate set or heard ([`Reading::rate`], null where only guessed, #2566),
//! with the beat rate heard after its measurement.

use super::{Cycle, Measurement, Position, Reading, Reference, ShapeSummary};
use serde::Serialize;

impl Serialize for Reading {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        /// The reading as written: its fields in order, with the beat
        /// rate heard after its measurement.
        #[derive(Serialize)]
        struct Written<'a> {
            label: &'a String,
            position: &'a Position,
            wind_h: &'a Option<f64>,
            date: &'a Option<String>,
            notes: &'a Option<String>,
            duration_s: &'a f64,
            bph: Option<u32>,
            bph_set: &'a Option<u32>,
            #[serde(skip_serializing_if = "Option::is_none")]
            bph_set_from: Option<crate::set_rate::BphFrom>,
            measurement: &'a Measurement,
            #[serde(flatten)]
            measured: Option<crate::timing::MeasuredRate>,
            cycles: &'a Vec<Cycle>,
            shape: &'a Option<ShapeSummary>,
            reference: &'a Option<Reference>,
            #[serde(skip_serializing_if = "Option::is_none")]
            run: &'a Option<crate::take::RunRead>,
            #[serde(skip_serializing_if = "Option::is_none")]
            complication: &'a Option<crate::complication::Stretch>,
            #[serde(skip_serializing_if = "Option::is_none")]
            temperature: &'a Option<crate::temperature::Temperature>,
        }
        // Every field named, so a new one cannot be left unwritten.
        let Reading {
            label,
            position,
            wind_h,
            date,
            notes,
            duration_s,
            bph: _,
            bph_set,
            bph_set_from,
            measurement,
            cycles,
            shape,
            reference,
            run,
            complication,
            temperature,
        } = self;
        // No beats of a watch where none is heard (Norm 148 on #2943,
        // `session/5`): the document counts them as `analyze/3` does, and
        // the measurement keeps its peaks for the readers that need them.
        let counted;
        let (beats, clean_fraction) = measurement.watch_counts();
        let measurement =
            if (beats, clean_fraction) == (measurement.beats, measurement.clean_fraction) {
                measurement
            } else {
                counted = Measurement {
                    beats,
                    clean_fraction,
                    ..measurement.clone()
                };
                &counted
            };
        Written {
            label,
            position,
            wind_h,
            date,
            notes,
            duration_s,
            bph: self.rate(),
            bph_set,
            bph_set_from: bph_set.and(*bph_set_from),
            measurement,
            measured: self.measured(),
            cycles,
            shape,
            reference,
            run,
            complication,
            temperature,
        }
        .serialize(s)
    }
}

impl Reading {
    /// The beats of a watch this reading counts
    /// ([`crate::measure::watch_beats`]): its measurement's beats where
    /// a watch is heard, 0 where none is, or none yet (under 10 s, as
    /// `analyze` counts it, #2333). What its JSON's `beats` and the
    /// `record` check give (Norm 148 on #2943).
    pub fn watch_beats(&self) -> usize {
        self.measurement.watch_beats(self.bph, self.bph_set).0
    }

    /// The beat rate set or heard for this reading, none where it was
    /// only guessed from noise or where the verdict hears no watch
    /// ([`crate::measure::rate_given`], Norm on #2548 and on #2669): what
    /// its JSON's `bph` and a session's header give (#2566).
    pub fn rate(&self) -> Option<u32> {
        let m = &self.measurement;
        crate::measure::rate_given(
            self.bph_set.is_some(),
            m.rate_guessed,
            m.watch_heard,
            m.awaiting,
        )
        .then_some(self.bph)
    }
}

impl Measurement {
    /// The beats of a watch this measurement counts and the beat rate it
    /// gives, read at `bph` with `bph_set` the rate set
    /// ([`crate::measure::watch_beats`]): a watch heard, and not still
    /// waiting for its verdict (#2333), gives its beats and `bph`; else
    /// 0, and the rate set or none.
    pub fn watch_beats(&self, bph: u32, bph_set: Option<u32>) -> (usize, Option<u32>) {
        crate::measure::watch_beats(self.heard_as_watch(), self.beats, bph, bph_set)
    }

    /// The beats of a watch this measurement counts and their clean
    /// share ([`crate::measure::watch_count`]): its own where a watch is
    /// heard and not still waiting for its verdict, else 0 and 0. What the
    /// session's JSON and CSV give (Norm 148 on #2943).
    pub fn watch_counts(&self) -> (usize, f64) {
        crate::measure::watch_count(self.heard_as_watch(), self.beats, self.clean_fraction)
    }
}
