//! Core signal processing for the timegrapher.
//!
//! The design measures every beat individually and keeps the result, so
//! that both live readings and long-horizon analysis (hours to days) read
//! from the same per-beat log. See `docs/` in the repository.

/// The key every surface shows wherever a beat error is grey for its
/// source (#1076), as a literal, for `concat!`:
/// [`power_reserve::GREY_BEAT_ERROR_KEY`].
#[macro_export]
macro_rules! grey_beat_error_key {
    () => {
        "Grey beat errors: from the drop, or source not recorded."
    };
}

pub mod amplitude;
pub mod amplitude_slope;
pub mod analysis;
pub mod analysis_take;
pub mod analyze_doc;
pub mod archive;
pub mod audio;
pub mod be_angle;
pub mod beat_cache;
pub mod beats;
#[cfg(test)]
mod break_fixture;
pub mod breaks;
pub mod calibre_page;
pub mod calibre_specs;
pub mod calibre_store;
pub mod calibres;
pub mod capture;
pub mod chart_scale;
pub mod checkpoint;
pub mod clean;
pub mod clock;
pub mod clockstore;
pub mod complication;
pub mod confidence;
pub mod copied;
pub mod cores;
pub mod csv;
pub mod csv_report;
pub mod cusum;
pub mod diagnose;
pub mod distribution;
pub mod doc_input;
pub mod dsp;
pub mod edge_takes;
pub mod escapement;
pub mod excerpt;
pub mod figure_text;
pub mod filter;
pub mod flac;
pub mod full_wind;
pub mod gappy;
pub mod heard_read;
pub mod hearing;
pub mod histogram;
pub mod icons;
pub mod input_domain;
pub mod joined;
pub mod keeper;
pub mod library;
pub mod live;
pub mod longrun;
pub mod longterm;
pub mod measure;
pub mod mixer;
mod named_store;
pub mod other_rate;
pub mod palette;
pub mod period_ticks;
pub mod periodicity;
pub mod plan;
pub mod poise;
pub mod poise_balance;
pub mod poise_case;
pub mod poise_compare;
pub mod poise_correction;
pub mod poise_picture;
pub mod poise_test;
pub mod pose;
pub mod position_cursor;
pub mod position_line;
pub mod position_names;
pub mod power_reserve;
pub mod process_usage;
pub mod profile;
pub mod reading_text;
pub mod recorder;
pub mod recording_order;
pub mod redact;
pub mod scenarios;
pub mod session;
pub mod session_doc;
pub mod set_rate;
pub mod shape;
pub mod sound_answers;
pub mod sound_sample;
pub mod spectrum;
pub mod sphere;
pub mod stand;
pub mod station;
pub mod station_scope;
pub mod steadiness;
pub mod steady_views;
pub mod stop;
pub mod stream;
pub mod synth;
pub mod system_fonts;
pub mod take;
pub mod take_context;
pub mod take_length;
pub mod take_note;
pub mod take_path;
pub mod temp_lock;
pub mod temperature;
pub mod templates;
pub mod test_marks;
pub mod text_report;
pub mod time_of_day;
pub mod timefreq;
pub mod timing;
pub mod train;
pub mod twostate;
pub mod update;
pub mod usbagc;
pub mod usbclock;
pub mod user_dirs;
pub mod user_guide;
pub mod waited;
pub mod walk;
pub mod watch_report;
pub mod wheel_lines;
pub mod whine;
pub mod xml;

pub use analysis::{analyze, Analysis, AnalysisConfig, Summary};
pub use audio::{load, Audio};
