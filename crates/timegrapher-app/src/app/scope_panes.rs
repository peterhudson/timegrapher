//! The Scope and Sound panes: the beats' waveform and the Tick Tock profiles.

use super::*;

// The kept-sound rule is core's (#483).
#[cfg(test)]
pub(super) use timegrapher_core::profile::kept_sound;
pub(super) use timegrapher_core::profile::{kept_culled, sound_at, thin_sound, SoundAt};

/// The Tick Tock profiles kept for a moment, and the seconds of beats
/// before it they were made over.
#[derive(Debug, Clone)]
pub(super) struct Kept {
    pub(super) span_s: f64,
    pub(super) sides: Profiles,
}

/// What a sound pane shows for a moment: the profiles, with a line for
/// their hover; or one line in their place.
pub(super) struct ShownSound {
    pub(super) profiles: Profiles,
    pub(super) line: Option<String>,
    pub(super) hover: Option<String>,
    /// What the band is ([`profiles::BAND_BEATS`] or
    /// [`profiles::BAND_AVERAGED`]).
    pub(super) band: &'static str,
    /// The moment shown is masked out, by core's rule for the sound kept
    /// there ([`timegrapher_core::profile::sound_at`]): the Scope draws no
    /// beats there either.
    pub(super) masked: bool,
    /// What each side's facts box says in its facts' place while the
    /// reading cards withhold: the cards' own wait, in their words
    /// ([`TimegrapherApp::cards_unheard`]; #2123). `None` while the cards
    /// have figures.
    pub(super) wait: Option<String>,
}

/// One line in a sound pane's plot's place.
fn not_shown(line: String, masked: bool) -> ShownSound {
    ShownSound {
        profiles: [None, None],
        line: Some(line),
        hover: None,
        band: profiles::BAND_BEATS,
        masked,
        wait: None,
    }
}

/// The moment `at` is masked out ([`SoundAt::Masked`]).
fn masked_at(at: &str) -> ShownSound {
    not_shown(format!("Masked at {at}"), true)
}

/// No beats were heard at `at` ([`SoundAt::NoBeats`]).
fn no_beats_at(at: &str) -> ShownSound {
    not_shown(format!("No beats at {at}"), false)
}

/// No sound was kept for `at` ([`SoundAt::NotKept`]).
fn none_kept_at(at: &str) -> ShownSound {
    not_shown(format!("No sound kept from {at}"), false)
}

/// One line in place of a sound pane's plot, as a pane too short for its
/// plot says so.
fn no_sound_line(ui: &mut egui::Ui, line: &str) {
    let pal = theme::pal(ui);
    ui.centered_and_justified(|ui| {
        ui.label(RichText::new(line).color(pal.text_secondary));
    });
}

impl TimegrapherApp {
    pub(super) fn profile_settings(&mut self, ui: &mut egui::Ui) {
        let accent = theme::pal(ui).accent;
        let o = &mut self.bench.panes_view.sound_opts;
        theme::tool_choice(
            ui,
            "Layout",
            "Tick above tock, or side by side as tg shows them",
            &mut o.side_by_side,
            &[
                (false, Icon::Stacked, "Stacked", "Tick above tock"),
                (
                    true,
                    Icon::Beside,
                    "Beside",
                    "Tick on the left, tock on the right, as tg shows them",
                ),
            ],
        );
        let mut db = o.scale == profiles::Scale::Decibels;
        theme::tool_switch(
            ui,
            Icon::Db,
            accent,
            "dB Scale",
            &mut db,
            "Show the level in decibels. Off: linear.",
        );
        o.scale = if db {
            profiles::Scale::Decibels
        } else {
            profiles::Scale::Linear
        };
        theme::bar_gap(ui);
        theme::tool_switch(
            ui,
            Icon::PalletFork,
            accent,
            "Edges",
            &mut o.edges,
            "The solid unlock, drop and peak lines: the edges amplitude and the beat error \
             are read from",
        );
        theme::tool_switch(
            ui,
            Icon::Notes,
            accent,
            "Sounds",
            &mut o.sounds,
            "The rings where the three sounds of each beat rise, Unlock Sound, Impulse \
             Sound and Drop Sound, named below the plot",
        );
        theme::bar_gap(ui);
        theme::tool_choice(
            ui,
            "Time From",
            "Where each side's time is measured from",
            &mut o.shared_clock,
            &[
                (
                    true,
                    Icon::OneClock,
                    "Shared",
                    "Tick and tock on one clock: the drops stand the beat error from the \
                     drop apart, and the unlocks the beat error from the unlock",
                ),
                (
                    false,
                    Icon::TwoClocks,
                    "Own Drop",
                    "Each side from its own drop, so both drops sit at 0 ms",
                ),
            ],
        );
        theme::bar_gap(ui);
        self.export_button(ui, Pane::Sound);
    }

    pub(super) fn sound_pane(&mut self, ui: &mut egui::Ui) {
        let end = self.sound_end_s();
        let shown = self.profiles_at(end);
        if let Some(line) = &shown.line {
            return no_sound_line(ui, line);
        }
        let i = self
            .bench
            .results
            .trend
            .partition_point(|p| p.t <= end + 1e-9);
        let drop_be = i
            .checked_sub(1)
            .and_then(|i| self.bench.results.trend[i].beat_error_ms);
        // Moved back, the moment first: the strip says it, and the hover
        // says where it was set.
        let note = match (self.moment_hover(), shown.hover) {
            (Some(m), Some(h)) => Some(format!("{m}\n{h}")),
            (m, h) => m.or(h),
        };
        profiles::draw(
            ui,
            &shown.profiles,
            self.bench.panes_view.sound_opts,
            drop_be,
            note.as_deref(),
            (shown.band, &self.no_facts_words(shown.wait)),
        );
    }

    /// What a Profile side with no facts says in their place: the cards'
    /// `wait` while they withhold (#2123); else "yet" only while listening
    /// at the newest beats, where more are to come, and otherwise that
    /// there are too few, as no more will come there (Hugh 99 on #2782).
    pub(super) fn no_facts_words(&self, wait: Option<String>) -> String {
        wait.unwrap_or_else(|| {
            let more_to_come = self.running() && self.bench.panes_view.strip_end.is_none();
            let words = if more_to_come {
                profiles::NO_FACTS_YET
            } else {
                profiles::NO_FACTS
            };
            words.to_string()
        })
    }

    /// The Tick Tock Profile's or the Scope's toolbar. The moment they
    /// show is said once, on the strip that sets it (#1068).
    pub(super) fn sound_tools(&mut self, ui: &mut egui::Ui, pane: Pane) {
        let help = if pane == Pane::Sound {
            help::PROFILE
        } else {
            help::SCOPE
        };
        theme::pane_toolbar(ui, pane.title(), help, |ui| {
            if pane == Pane::Sound {
                self.profile_settings(ui);
            } else {
                scope::settings(ui, &mut self.bench.panes_view.scope_view);
                self.export_button(ui, pane);
            }
        });
    }

    /// When the strip has been moved off the newest beats, the time at its
    /// newest edge, which the sound panes show.
    pub(super) fn sound_moment(&self) -> Option<String> {
        self.bench
            .panes_view
            .strip_end
            .is_some()
            .then(|| format!("at {}", length_text(self.strip_end_s())))
    }

    /// For a pane's hover when the strip is moved back: the moment, and
    /// that the strip set it.
    pub(super) fn moment_hover(&self) -> Option<String> {
        Some(format!("{}, set by the Paper Strip.", self.sound_moment()?))
    }

    /// The Tick Tock profiles for the window ending at `end`, the strip's
    /// newest edge ([`Self::sound_shown_at`]); or, while the reading cards
    /// show no figures, none: the profiles describe the same beats as the
    /// readings, so their shapes and facts are withheld whenever the
    /// cards' figures are, by the cards' one verdict
    /// ([`Self::cards_unheard`]; #1965, #2123). The empty plots are left,
    /// as before any beat, their facts boxes saying the cards' wait in the
    /// cards' words; a masked moment still says so. Beats with no run long
    /// enough to fit a rate still draw: lining up their sounds needs no
    /// rate (Norm 262 on #3690).
    pub(super) fn profiles_at(&mut self, end: f64) -> ShownSound {
        let r = self.card_reading();
        let no_run = r.as_ref().is_some_and(|r| r.no_run);
        let Some((wait, _)) = self.cards_state(r).2.filter(|_| !no_run) else {
            return self.sound_shown_at(end);
        };
        // Core's mask rule alone: no sound kept is asked for.
        let masked = matches!(
            sound_at::<()>(
                &[],
                (end, self.bench.take.average_s),
                &self.bench.take.masked,
                &[],
                |_| 0.0
            ),
            SoundAt::Masked
        );
        if masked {
            return masked_at(&length_text(end));
        }
        ShownSound {
            profiles: [None, None],
            line: None,
            hover: None,
            band: profiles::BAND_BEATS,
            masked: false,
            wait: Some(wait),
        }
    }

    /// The Tick Tock profiles for the window ending at `end`: the latest
    /// while listening at the newest beats; else, unless the take is
    /// stopped and read whole, what the session kept for it
    /// ([`timegrapher_core::profile::sound_at`]), else worked out from the
    /// recording (none until that is done); or the line to show in their
    /// place.
    fn sound_shown_at(&mut self, end: f64) -> ShownSound {
        let at = length_text(end);
        let shown = |profiles: Profiles, hover: Option<String>| ShownSound {
            profiles,
            line: None,
            hover,
            band: profiles::BAND_BEATS,
            masked: false,
            wait: None,
        };
        let line = |l: String| not_shown(l, false);
        if self.running() && self.bench.panes_view.strip_end.is_none() {
            let p = self
                .bench
                .recording
                .live
                .as_ref()
                .map_or([None, None], |l| l.tick_profiles().clone());
            return shown(p, None);
        }
        if let Some(kept) = &self.bench.keeping.no_sound {
            return self.kept_average(kept, end);
        }
        let beats = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(&[][..], |l| l.beats());
        let window = (end, self.bench.take.average_s);
        let masked = &self.bench.take.masked;
        // A stopped take read whole works every moment out from its sound,
        // as its file does, never from the sound kept while listening: cut
        // at other beats on other guides, that differs from the file's
        // (#2151, #3374, Norm 261). Otherwise a sound kept whose window
        // reaches into a mask made since is none of the take's file's:
        // that moment is worked out from the sound kept, as the file's
        // is (#3370), not said to be masked when it isn't.
        let read_whole = self.stopped_take().is_some();
        let kept: Vec<(f64, &Kept)> = (self.bench.results.sound_history.iter())
            .filter(|(at, k)| !read_whole && !kept_culled(*at, k.span_s, masked))
            .map(|(at, k)| (*at, k))
            .collect();
        match sound_at(&kept, window, masked, beats, |k| k.span_s) {
            SoundAt::Kept { coarse, sound, .. } => {
                let mut hover = Vec::new();
                if coarse {
                    hover.push("Shapes from then are kept once a minute".to_string());
                }
                if sound.span_s != self.sound_span() {
                    hover.push(format!(
                        "Made over the {} s Average Over set then",
                        sound.span_s
                    ));
                }
                let p = sound.sides.clone();
                shown(p, (!hover.is_empty()).then(|| hover.join("\n")))
            }
            SoundAt::Masked => masked_at(&at),
            SoundAt::NoBeats => no_beats_at(&at),
            SoundAt::NotKept => {
                self.poll_sound_job();
                let rev = self.bench.take.rev;
                let worked_out = match &self.bench.results.sound_at {
                    Some((k, p)) if (k.at - end).abs() < 0.5 && k.holds(rev) => Some(p.clone()),
                    _ => None,
                };
                match worked_out {
                    Some(p) => shown(p, None),
                    None if self.start_sound_job(end) => {
                        line("Working it out from the recording…".to_string())
                    }
                    // At the newest beats, before any sound is kept: the
                    // empty plots.
                    None if self.bench.panes_view.strip_end.is_none() => shown([None, None], None),
                    None => none_kept_at(&at),
                }
            }
        }
    }

    /// For a take kept without its sound: the Tick Tock Profile over the
    /// Average Over window ending at `end`, averaged from the 2 s profiles
    /// it kept (`kept`; [`timegrapher_core::profile::profile_at`], #979),
    /// with what it is made of for the hover; or the line in its place.
    fn kept_average(
        &self,
        kept: &[timegrapher_core::analysis_take::StretchProfiles],
        end: f64,
    ) -> ShownSound {
        use timegrapher_core::profile::{profile_at, ProfileAt};
        let at = length_text(end);
        let Some(live) = self.bench.recording.live.as_ref() else {
            return no_beats_at(&at);
        };
        let osc_period_s = 2.0 * timegrapher_core::power_reserve::beat_s(live.bph());
        let sides = match profile_at(
            kept,
            (end, self.bench.take.average_s),
            &self.bench.take.masked,
            self.bench.take.take_breaks.as_deref().unwrap_or_default(),
            live.beats(),
            osc_period_s,
            &live.config().analysis.amplitude,
        ) {
            ProfileAt::Averaged(sides) => *sides,
            ProfileAt::Masked => return masked_at(&at),
            ProfileAt::NoBeats => return no_beats_at(&at),
            ProfileAt::NotKept => return none_kept_at(&at),
        };
        let mut hover: Vec<String> = ["Tick", "Tock"]
            .iter()
            .zip(&sides)
            .map(|(name, s)| match s {
                Some(s) => {
                    let what = match s.stretches {
                        1 => "the 2 s profile".to_string(),
                        n => format!("average of {n} 2 s profiles"),
                    };
                    let (a, b) = (length_text(s.from_s), length_text(s.to_s));
                    let other = match s.other_window {
                        0 => String::new(),
                        1 => "; 1 on a different window left out".to_string(),
                        n => format!("; {n} on a different window left out"),
                    };
                    format!("{name}: {what}, {a} to {b}{other}")
                }
                None => format!("{name}: none kept"),
            })
            .collect();
        hover.push(format!("Band: {}", profiles::BAND_AVERAGED));
        hover.push("This take kept no sound".to_string());
        ShownSound {
            profiles: sides.map(|s| s.map(|s| s.profile)),
            line: None,
            hover: Some(hover.join("\n")),
            band: profiles::BAND_AVERAGED,
            masked: false,
            wait: None,
        }
    }

    /// The Scope pane: the latest beats' sound up to the time on show, from
    /// what the live engine still holds, else read from the recording.
    pub(super) fn scope_pane(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let view = self.bench.panes_view.scope_view;
        let end = self.sound_end_s();
        let shown = self.profiles_at(end);
        // Masked out where the profile says so, by the same rule.
        if let (true, Some(line)) = (shown.masked, &shown.line) {
            return no_sound_line(ui, line);
        }
        let profiles = shown.profiles;
        let has_sound = self.bench.keeping.no_sound.is_none();
        let Some(live) = self.bench.recording.live.as_ref().filter(|_| has_sound) else {
            let words = if self.bench.recording.live.is_none() {
                "Listen to a watch or open a recording to see its sound here."
            } else {
                "This take's sound was removed, so there is no waveform to show."
            };
            ui.label(RichText::new(words).color(pal.text_tertiary));
            return;
        };
        let beat_s = beat_s_at(live, end);
        let split = view.zoom.split();
        let specs: Vec<(&'static str, bool, Color32)> = if split {
            vec![("Tick", true, pal.tick), ("Tock", false, pal.tock)]
        } else {
            vec![("Tick", true, pal.text_secondary)]
        };
        let picks: Vec<Vec<timegrapher_core::beats::Beat>> = specs
            .iter()
            .map(|&(_, even, _)| {
                scope::pick(live.beats(), view.zoom, beat_s, view.ring, end, Some(even))
            })
            .collect();
        // The marks from the profile nearest the moment shown, as the
        // Tick Tock Profile shows them.
        let fs = live.sample_rate() as f64;
        let (before, after) = view.zoom.window(beat_s);
        // Each beat from the traces already drawn, else from the sound the
        // engine still holds; only the rest need reading from the recording.
        let known = self.scope_traces_known(&picks, view.zoom, beat_s);
        let missing: Vec<&timegrapher_core::beats::Beat> = picks
            .iter()
            .flatten()
            .zip(known.iter().flatten())
            .filter_map(|(b, t)| t.is_none().then_some(b))
            .collect();
        let none_known = known.iter().flatten().all(Option::is_none);
        let times = missing.iter().map(|b| b.time);
        // A little either side, so rounding never cuts a trace short.
        let lo = (times.clone().fold(f64::INFINITY, f64::min) - before - 0.015).max(0.0);
        let hi = times.fold(f64::NEG_INFINITY, f64::max) + after + 0.005;
        let listening = self.running();
        let (audio, note) = if lo >= hi || (listening && !none_known) {
            // Nothing more to read, or while listening a beat whose sound
            // went before it was drawn: the others carry on without it.
            (None, None)
        } else {
            self.poll_scope_job();
            match self.scope_cut(lo, hi) {
                Some(cut) => cut,
                None if none_known => {
                    return no_sound_line(ui, &format!("No sound kept from {}", length_text(end)));
                }
                // Some beats drawn from what is held, the rest not kept:
                // said over the Scope.
                None => (
                    None,
                    Some(format!("No sound kept from {}", length_text(end))),
                ),
            }
        };
        let moment = self.moment_hover();
        let rows: Vec<scope::Row> = specs
            .iter()
            .zip(&picks)
            .zip(known)
            .map(|((&(label, even, color), beats), kept)| {
                let traces = beats
                    .iter()
                    .zip(kept)
                    .filter_map(|(b, k)| {
                        k.or_else(|| {
                            let (x, t0, rate) = audio.as_ref()?;
                            scope::trace(x, *rate, *t0, b, view.zoom, beat_s)
                        })
                    })
                    .collect();
                let side = profiles[usize::from(!even)].as_ref();
                let marks = if view.zoom.marks() {
                    scope_marks(side, pal, moment.as_deref())
                } else {
                    Vec::new()
                };
                scope::Row {
                    label: if split { label } else { "" },
                    traces,
                    color,
                    marks,
                }
            })
            .collect();
        if let Some(n) = note {
            ui.label(RichText::new(n).small().color(pal.text_tertiary));
        }
        let rate = audio.as_ref().map_or(fs, |a| a.2);
        scope::draw(ui, &rows, view.zoom, beat_s, rate);
    }

    /// Each of `picks`' traces at `zoom` and `beat_s` already known for
    /// the take on show ([`scope_known`]); None for those to read from the
    /// recording.
    pub(super) fn scope_traces_known(
        &mut self,
        picks: &[Vec<timegrapher_core::beats::Beat>],
        zoom: scope::Zoom,
        beat_s: f64,
    ) -> Vec<Vec<Option<Vec<f32>>>> {
        let Some(live) = self.bench.recording.live.as_ref() else {
            return picks.iter().map(|row| vec![None; row.len()]).collect();
        };
        let kept = &mut self.bench.results.scope_traces;
        scope_known(live, kept, picks, (self.bench.take.rev, zoom, beat_s))
    }

    /// The sound from `lo` to `hi` s from the recording read in the
    /// background, with the line to show over the Scope while it is read,
    /// or when it can't be read; None when no sound of it is kept.
    pub(super) fn scope_cut(&mut self, lo: f64, hi: f64) -> Option<ScopeSound> {
        match &self.bench.results.scope_audio {
            // What was asked for of this take covers these beats: use
            // what was read, even when the recording ended before it, and
            // never ask again for a stretch that couldn't be read. Sound
            // read from the take before is never drawn (#1988).
            Some(read) if read.covers(self.bench.take.rev, lo, hi) => match &read.got {
                Ok(sp) => {
                    let i0 =
                        (((lo - sp.t0) * sp.rate).floor().max(0.0) as usize).min(sp.mono.len());
                    let i1 = (((hi - sp.t0) * sp.rate).ceil().max(0.0) as usize)
                        .clamp(i0, sp.mono.len());
                    let cut = (
                        sp.mono[i0..i1].to_vec(),
                        sp.t0 + i0 as f64 / sp.rate,
                        sp.rate,
                    );
                    Some((Some(cut), None))
                }
                Err(e) => Some((None, Some(format!("Couldn't read the sound here: {e}.")))),
            },
            _ => self.start_scope_job(lo, hi).then(|| {
                (
                    None,
                    Some("Reading the sound from the recording…".to_string()),
                )
            }),
        }
    }

    pub(super) fn poll_scope_job(&mut self) {
        if let Some(rx) = &self.bench.results.scope_job {
            match rx.try_recv() {
                Ok(cut) => {
                    self.bench.results.scope_audio = Some(cut);
                    self.bench.results.scope_job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.bench.results.scope_job = None;
                    self.bench.results.scope_audio = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    /// Read the sound from `lo` to `hi` seconds (and two seconds either
    /// side) from the recording open, or while listening from the take
    /// being recorded ([`Self::heard_files`]).
    /// False when there is no recording to read it from.
    pub(super) fn start_scope_job(&mut self, lo: f64, hi: f64) -> bool {
        if self.bench.results.scope_job.is_some() {
            return true;
        }
        let (mut a, mut b) = ((lo - 2.0).max(0.0), hi + 2.0);
        // The two seconds either side only while they stay in the same
        // stretch of sound: across a pause or break they would be read at
        // the wrong time, and kept for later looks.
        let heard = match self.recording_files(a, b) {
            None if self.bench.session.mic() => {
                (a, b) = (lo, hi);
                self.recording_files(lo, hi)
            }
            heard => heard,
        };
        let Some((files, shift)) = heard else {
            return false;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let take = self.bench.take.rev.opens;
        std::thread::spawn(move || {
            let got = read_shifted(&files, a, b - a, shift);
            let _ = tx.send(ScopeRead {
                take,
                from: a,
                to: b,
                got,
            });
        });
        self.bench.results.scope_job = Some(rx);
        true
    }

    /// While listening, the sound files recorded so far, written out so
    /// they can be read, and how far the take's time from `lo` to `hi`
    /// runs ahead of the sound kept ([`crate::session::Session::sound_shift`]).
    /// The engine holds only the last few seconds, so a moment further
    /// back is read from these. None with no recording, or with a pause
    /// or break between `lo` and `hi`: the sound either side of it isn't
    /// one stretch.
    fn heard_files(&mut self, lo: f64, hi: f64) -> Option<(Vec<PathBuf>, f64)> {
        let shift = self.bench.session.sound_shift(lo, hi)?;
        let r = self.bench.session.recorder.as_mut()?;
        r.flush().ok()?;
        Some((r.segment_paths(), shift))
    }

    /// The files the take's sound from `lo` to `hi` is read from, and how
    /// far the take's time there runs ahead of theirs: while listening or
    /// paused, those recorded so far ([`Self::heard_files`]); an opened
    /// file's own. None with neither.
    fn recording_files(&mut self, lo: f64, hi: f64) -> Option<(Vec<PathBuf>, f64)> {
        if self.bench.session.mic() {
            return self.heard_files(lo, hi);
        }
        let files = self.opened_files();
        (!files.is_empty()).then_some((files, 0.0))
    }

    /// The opened recording's files; none where no file is open.
    pub(super) fn opened_files(&self) -> Vec<PathBuf> {
        if self.bench.recording.input != Input::File {
            return Vec::new();
        }
        let path = PathBuf::from(self.bench.recording.file_path.trim());
        recordings_in(&path).unwrap_or_default()
    }

    /// Start working out the sound at `shown_at` from its recording
    /// ([`Self::sound_source`]), unless one is already under way, from its
    /// window's beats outside every mask (Norm 261 on #3373). False when
    /// there is none to read.
    fn start_sound_job(&mut self, shown_at: f64) -> bool {
        // One at a time: while the strip is dragged, the next starts when
        // this one is done.
        if self.bench.results.sound_job.is_some() {
            return true;
        }
        let Some((live, end, kept)) = self.sound_source(shown_at) else {
            return false;
        };
        let Some(bph) = live.bph_at(end) else {
            return false;
        };
        let span = live.config().profile_s.max(0.5);
        let from = (end - span).max(0.0);
        // A little audio either side of the beats for the template windows.
        let (a0, a1) = (from - 0.05, end + 0.05);
        // The masks are in the take's time; a Stop read's beats are in its
        // sound's, which leaves the pauses out.
        let masked = |t: f64| {
            let at = match kept {
                Some(_) => self.bench.session.elapsed_of(t).unwrap_or(t),
                None => t,
            };
            timegrapher_core::session::in_mask(&self.bench.take.masked, at)
        };
        let beats: Vec<timegrapher_core::beats::Beat> = live
            .beats()
            .iter()
            .filter(|b| b.time >= from && b.time < end && !masked(b.time))
            .map(|b| timegrapher_core::beats::Beat {
                time: b.time - a0.max(0.0),
                ..*b
            })
            .collect();
        let cfg = live.config().analysis.clone();
        let guides = live.profile_guides_at(end);
        let period = 7200.0 / bph as f64;
        let win = live.profile_window_at(end, period / 2.0);
        let Some((files, shift)) = kept.or_else(|| self.recording_files(a0, a1)) else {
            return false;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // Only this stretch is read, however long the recording; when
            // it can't be, the answer is no profile, not another try.
            let a0 = a0.max(0.0);
            let p = match read_shifted(&files, a0, a1 - a0, shift) {
                Ok(sp) => {
                    let beats: Vec<_> = beats
                        .iter()
                        .map(|b| timegrapher_core::beats::Beat {
                            time: b.time + a0 - sp.t0,
                            ..*b
                        })
                        .collect();
                    timegrapher_core::profile::profiles_from_audio(
                        &sp.mono,
                        sp.rate,
                        &beats,
                        period,
                        &cfg,
                        (guides, win),
                    )
                }
                Err(_) => [None, None],
            };
            let _ = tx.send(p);
        });
        self.bench.results.sound_job = Some((SoundKey::now(shown_at, self.bench.take.rev), rx));
        true
    }

    /// What the sound at `end` is worked out from: the engine whose beats
    /// it is cut at, `end` in that engine's time, and for a stopped take
    /// the sound kept so far, read in its own time: its Stop read's, as
    /// its file opens (#2151, #3370). Otherwise the live engine, and the
    /// take's recording files ([`Self::recording_files`]): with no Stop
    /// read (one carried on after its save, #3012) or still listening,
    /// those recorded so far; an opened file's own.
    fn sound_source(&self, end: f64) -> Option<SoundSource<'_>> {
        if let Some(s) = self.stopped_take() {
            let r = self.bench.session.recorder.as_ref()?;
            let at = self.bench.session.audio_of(end)?;
            return Some((&s.live, at, Some((r.segment_paths(), 0.0))));
        }
        Some((self.bench.recording.live.as_ref()?, end, None))
    }

    fn poll_sound_job(&mut self) {
        // Profiles read for another take, or at settings changed since,
        // are read again.
        let rev = self.bench.take.rev;
        if self
            .bench
            .results
            .sound_job
            .as_ref()
            .is_some_and(|j| !j.0.holds(rev))
        {
            self.bench.results.sound_job = None;
        }
        if let Some((k, rx)) = &self.bench.results.sound_job {
            match rx.try_recv() {
                Ok(p) => {
                    self.bench.results.sound_at = Some((*k, p));
                    self.bench.results.sound_job = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.bench.results.sound_at = Some((*k, [None, None]));
                    self.bench.results.sound_job = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
    }
}

/// Where a moment's sound is worked out from ([`TimegrapherApp::sound_source`]).
type SoundSource<'a> = (&'a LiveAnalyzer, f64, Option<(Vec<PathBuf>, f64)>);

/// The sound `files` hold from `from` for `len` seconds of the take's
/// time, which runs `shift` seconds ahead of theirs: read in the sound's
/// own seconds, kept in the take's.
fn read_shifted(
    files: &[PathBuf],
    from: f64,
    len: f64,
    shift: f64,
) -> Result<crate::span::Span, String> {
    crate::span::read(files, from - shift, len).map(|mut sp| {
        sp.t0 += shift;
        sp
    })
}

/// Sound read for the Scope (samples, start s, rate) and the line to show
/// over it.
type ScopeSound = (Option<(Vec<f32>, f64, f64)>, Option<String>);

/// One Beat at `end`, seconds, on the Scope and the Paper Strip: it
/// follows the beat rate of the watch heard then, also once Auto has let
/// that rate go (#3810), core's [`LiveAnalyzer::UNKNOWN_BPH`] until known.
pub(super) fn beat_s_at(live: &LiveAnalyzer, end: f64) -> f64 {
    let bph = live.bph_at(end).unwrap_or(LiveAnalyzer::UNKNOWN_BPH);
    3600.0 / f64::from(bph.max(1))
}

/// Where a beat's trace is kept: the take, and the beat's index and time
/// at this zoom and beat.
fn scope_key(
    take: u64,
    b: &timegrapher_core::beats::Beat,
    zoom: scope::Zoom,
    beat_s: f64,
) -> ScopeKey {
    ScopeKey {
        take,
        index: b.index,
        time: b.time.to_bits(),
        zoom,
        beat: beat_s.to_bits(),
    }
}

/// Each of `picks`' traces from the traces already drawn of the take on
/// show (`rev`), else from the sound the engine still holds, keeping the
/// newest `SCOPE_KEPT`; None for those that need reading from the
/// recording. A trace kept from another take is never drawn (#1988 N1).
fn scope_known(
    live: &LiveAnalyzer,
    kept: &mut std::collections::VecDeque<(ScopeKey, Vec<f32>)>,
    picks: &[Vec<timegrapher_core::beats::Beat>],
    (rev, zoom, beat_s): (Revision, scope::Zoom, f64),
) -> Vec<Vec<Option<Vec<f32>>>> {
    let fs = live.sample_rate() as f64;
    let (before, after) = zoom.window(beat_s);
    let mut trace = |b: &timegrapher_core::beats::Beat| {
        let k = scope_key(rev.opens, b, zoom, beat_s);
        if let Some((_, t)) = kept.iter().find(|(c, _)| *c == k) {
            return Some(t.clone());
        }
        let (a, z) = (b.time - before - 0.015, b.time + after + 0.005);
        let t = live
            .sound(a, z - a)
            .and_then(|x| scope::trace(x, fs, a, b, zoom, beat_s))?;
        kept.push_back((k, t.clone()));
        Some(t)
    };
    let known = picks
        .iter()
        .map(|row| row.iter().map(&mut trace).collect())
        .collect();
    while kept.len() > SCOPE_KEPT {
        kept.pop_front();
    }
    known
}

/// The Unlock and Drop marks from the Tick Tock Profile nearest the moment
/// shown; their hovers start with `moment` when the strip is moved back.
fn scope_marks(
    profile: Option<&TickProfile>,
    pal: &theme::Palette,
    moment: Option<&str>,
) -> Vec<scope::Mark> {
    let mut marks = Vec::new();
    let Some(p) = profile else {
        return marks;
    };
    if let Some(ms) = p.unlock_ms {
        marks.push(scope::Mark {
            ms,
            color: pal.unlock,
            name: "Unlock",
            moment: moment.map(str::to_string),
        });
    }
    if let Some(ms) = p.drop_ms {
        marks.push(scope::Mark {
            ms,
            color: pal.drop,
            name: "Drop",
            moment: moment.map(str::to_string),
        });
    }
    marks
}
