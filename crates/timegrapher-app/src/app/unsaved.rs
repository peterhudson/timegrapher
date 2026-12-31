//! What a session left unsaved: its sound, or for a Power Reserve Test
//! kept as its analysis alone, its analysis kept in parts as it went
//! (2c of #1514), offered back at the next start.

use super::*;
use timegrapher_core::recorder::{hours_gone, mend_positions, RecordedSetup};

/// A session that was never saved or thrown away: the app quit without
/// asking (on macOS, Cmd+Q and Quit in the app menu or the Dock), or was
/// stopped (a crash, a logout, a shutdown).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct KeptSound {
    pub(super) dir: PathBuf,
    /// "2026-10-21 14.32", from its session.json, in this computer's time.
    pub(super) started: Option<String>,
    /// How long its sound is, read from the sound on disk (#2431); for a
    /// test kept in parts, as far as its parts reach. None when it can't
    /// be read, never a length short of it.
    pub(super) duration_s: Option<f64>,
    pub(super) bytes: u64,
    /// The take it was recording into as it went, which holds all of it
    /// but its last few seconds, or lacks what `take_lacks` says.
    pub(super) streamed_to: Option<PathBuf>,
    /// What that take lacks, in words, when it is more than its last few
    /// seconds or can't be known: this is then the only place it is, and
    /// is offered as sound never saved (#4032).
    pub(super) take_lacks: Option<String>,
    /// A Power Reserve Test kept as its analysis alone: no sound, its
    /// analysis kept in parts up to `duration_s` ([`checkpoint::only`]).
    pub(super) parts: bool,
    /// Only its last part is here: hours its session file lists were kept
    /// in the take it was recording into alone (#2040), and that take has
    /// since been moved or deleted. `duration_s` is then not given.
    pub(super) partial: bool,
    /// The input it was heard on, where its session.json gives one, as
    /// the settings keep a station's microphone (#3453): its USB port, for
    /// a card's name may be another's by now (#4165), else its endpoint id.
    pub(super) device_id: Option<String>,
}

/// What an earlier run of the app left behind, which the status bar offers
/// on every station's tab (#3685).
#[derive(Default)]
pub(super) struct LastRun {
    /// A crash record from an earlier run not yet looked at, and whether
    /// its text is showing.
    pub(super) crash: Option<PathBuf>,
    pub(super) crash_shown: bool,
    /// Sound kept from earlier sessions, offered back one at a time.
    pub(super) kept: Vec<KeptSound>,
    /// The recording Open was pressed for on the notice, and the folder of
    /// the sound it offers, which leaves [`Self::kept`] once it opens.
    pub(super) kept_opening: Option<(PathBuf, PathBuf)>,
    /// The kept sound Delete… is asking about.
    pub(super) kept_delete_ask: Option<PathBuf>,
}

impl KeptSound {
    /// What it is, as the notice and its dialogs name it: "sound", or a
    /// test's "analysis".
    pub(super) fn what(&self) -> &'static str {
        if self.parts {
            "analysis"
        } else {
            "sound"
        }
    }

    /// What the start notice says of it: when it started, how much it
    /// holds, and what can be done with it.
    pub(super) fn notice(&self) -> String {
        let started = self
            .started
            .as_ref()
            .map_or(String::new(), |s| format!(": started {s}"));
        let size = size_text(self.bytes);
        if self.parts {
            // A test kept as its analysis alone: how much it recorded,
            // never its run (2c of #1514, #1806).
            let recorded = self
                .duration_s
                .map_or(String::new(), |d| format!(", {}", recorded_text(d)));
            format!(
                "An unsaved Power Reserve Test was found (Analysis Only){started}{recorded}, \
                 {size}. Open it, move it to a folder of your own, or delete it?"
            )
        } else if let (Some(take), Some(lacks)) = (&self.streamed_to, &self.take_lacks) {
            let long = self
                .duration_s
                .map_or(String::new(), |d| format!(", {} long", length_text(d)));
            let last = if self.partial {
                " It holds only the last part of what was heard."
            } else {
                ""
            };
            format!(
                "The recording of \"{}\" into its folder was cut off, and the take \
                 there {lacks}. A copy with that sound is kept here{long}, {size}.{last} Open the \
                 copy, move it into a folder of your own, or delete it?",
                take_name(take)
            )
        } else if self.partial {
            format!(
                "Sound from an earlier session wasn't saved{started}, {size}. Only its last part \
                 is here: the take it was recording into held the rest, and has since been \
                 moved or deleted. Open it, move it into a folder of your own, or delete it?"
            )
        } else {
            let long = self
                .duration_s
                .map_or(String::new(), |d| format!(", {} long", length_text(d)));
            format!(
                "Sound from an earlier session wasn't saved{started}{long}, {size}. Open it, \
                 move it into a folder of your own, or delete it?"
            )
        }
    }

    /// [`Self::what`] in a title's capitals.
    pub(super) fn what_title(&self) -> &'static str {
        if self.parts {
            "Analysis"
        } else {
            "Sound"
        }
    }
}

/// The take `take`'s name, as the start notice gives it.
pub(super) fn take_name(take: &Path) -> String {
    take.file_name().map_or_else(
        || take.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

/// The take the sound left in `dir` was recording into, and what that
/// lacks of it: [`KeptSound::streamed_to`] and [`KeptSound::take_lacks`].
fn its_take(dir: &Path) -> (Option<PathBuf>, Option<String>) {
    let take = take_io::streamed_to(dir);
    let lacks = take.as_deref().and_then(|t| take_lacks(dir, t));
    (take, lacks)
}

/// What `take` lacks of the sound left in `dir`, for
/// [`KeptSound::take_lacks`].
fn take_lacks(dir: &Path, take: &Path) -> Option<String> {
    use timegrapher_core::recorder::{sound_not_in, NotIn};
    match sound_not_in(dir, take) {
        NotIn::Seconds => None,
        NotIn::Lacks(s) => Some(format!("lacks {} of its sound", length_text(s))),
        NotIn::Unknown => Some("may lack some of its sound".to_string()),
    }
}

/// Why the sound can't be saved once the hours its take held alone are
/// gone: the refusal's second line, and the status bar's hover (#2052).
pub(super) const HOURS_GONE: &str =
    "Its earlier part was kept only in its take, and the take no longer holds it.";

impl TimegrapherApp {
    /// The station the unsaved take `k` was recorded on, by its
    /// microphone, while a station still has it.
    fn kept_station(&self, k: &KeptSound) -> Option<usize> {
        let on = k.device_id.as_ref()?;
        let kept = |m: &String, sure| self.stands.pairing.mic_kept(m, sure);
        (self.stations.iter())
            .position(|s| s.mic.as_ref().is_some_and(|m| kept(m, s.mic_sure) == *on))
    }

    /// Open the first unsaved take, `k`, from `path` (its take, or its own
    /// sound) on the tab of the station that recorded it, else on the
    /// bench on show (#3532). A station that listens, or has a test set
    /// up, is left at it. It is offered until it has opened, so Cancel at a
    /// question asked first, or as it opens, leaves it (#4106).
    pub(super) fn open_kept(&mut self, k: &KeptSound, path: &Path) {
        self.last_run.kept_opening = Some((path.to_path_buf(), k.dir.clone()));
        let own = self.kept_station(k);
        if let Some(s) = own.filter(|&s| self.station_busy(s).is_none()) {
            self.show_station(s);
        }
        // Its tab shows it, not Watches (#3992).
        self.watches_view.view = View::Bench;
        self.open_recording(path, true);
    }

    /// The unsaved take offered first, unless it is opening on a tab.
    pub(super) fn kept_offered(&self) -> Option<&KeptSound> {
        let opening = (0..self.bench_count()).any(|i| {
            let b = self.bench_at(i);
            b.recording.batch.is_some() && self.opens_kept(b)
        });
        self.last_run.kept.first().filter(|_| !opening)
    }

    /// Look again at the take the unsaved sound in `dir` was recording into,
    /// as the start did: it may have gone since, or be another by now. Just
    /// before the sound is called a copy, and before it goes (#4493).
    /// Whether what is said of it changed.
    pub(super) fn look_at_its_take(&mut self, dir: &Path) -> bool {
        let Some(k) = self.last_run.kept.iter_mut().find(|k| k.dir == dir) else {
            return false;
        };
        let now = its_take(dir);
        let said = (&k.streamed_to, &k.take_lacks);
        let changed = said != (&now.0, &now.1);
        (k.streamed_to, k.take_lacks) = now;
        changed
    }

    /// The app deleted a take, or its sound: look again at the takes of all
    /// the unsaved sound offered, so none is said to be there still (#4563).
    /// Not at one being moved, which follows as the move ends.
    pub(super) fn look_at_their_takes(&mut self) {
        let still = |k: &&KeptSound| !k.streamed_to.as_ref().is_some_and(|t| self.moving_holds(t));
        let kept = self.last_run.kept.iter().filter(still);
        for dir in kept.map(|k| k.dir.clone()).collect::<Vec<_>>() {
            self.look_at_its_take(&dir);
        }
    }

    /// A take, or the whole Watches folder, moved in the app from `from` to
    /// `to`: unsaved sound that is a copy of a take there stays known as
    /// one (#4532), after Later and at the next start too.
    pub(super) fn kept_take_moved(&mut self, from: &Path, to: &Path) {
        for e in std::fs::read_dir(scratch_dir())
            .into_iter()
            .flatten()
            .flatten()
        {
            if take_io::note_moved(&e.path(), from, to) {
                self.look_at_its_take(&e.path());
            }
        }
    }

    /// Whether the take `b` has is the one Open was pressed for on the notice.
    fn opens_kept(&self, b: &bench::Bench) -> bool {
        let opening = self.last_run.kept_opening.as_ref();
        opening.is_some_and(|(path, _)| b.has_take(path).is_some())
    }

    /// The bench shows what it opened, read whole: the sound on the notice
    /// that it was opened for is offered no more.
    pub(super) fn kept_opened(&mut self) {
        if self.bench.recording.batch.is_none() && self.opens_kept(&self.bench) {
            if let Some((_, dir)) = self.last_run.kept_opening.take() {
                self.last_run.kept.retain(|k| k.dir != dir);
            }
        }
    }

    /// What leads the notice of the unsaved take `k`: how many are left to
    /// look at, with more than one, and the station it was recorded on,
    /// by its microphone, with several stations (#3453).
    pub(super) fn kept_lead(&self, k: &KeptSound) -> String {
        let left = self.last_run.kept.len();
        let station = (self.stations.len() > 1)
            .then(|| self.kept_station(k))
            .flatten()
            .map(|i| self.station_title(i));
        match (left > 1, station) {
            (false, None) => String::new(),
            (false, Some(s)) => format!("This take was recorded on {s}. "),
            (true, None) => format!("{left} unsaved takes were found. "),
            (true, Some(s)) => {
                format!("{left} unsaved takes were found. This one was recorded on {s}. ")
            }
        }
    }

    /// Let go of the session's own copy of each hour its take holds
    /// whole, once that copy is kept as FLAC (#2040): listening does it as
    /// it writes, this does it after a Stop.
    pub(super) fn tidy_recording(&mut self) {
        let Some(r) = self
            .bench
            .session
            .recorder
            .as_mut()
            .filter(|r| r.releasing())
        else {
            return;
        };
        if let Err(e) = r.tidy() {
            applog::warn(&format!("couldn't tidy the session's folder: {e}"));
        }
    }

    /// Look again at whether the session's take still holds its sound, as
    /// [`Recorder::look_at_saved_copy`] does: when a save fails, and before
    /// the session's own copy is let go (#3897).
    pub(super) fn look_at_saved_copy(&mut self) {
        if let Some(r) = self.bench.session.recorder.as_mut() {
            r.look_at_saved_copy();
        }
    }

    /// Whether the session's take was found, when last looked at, no longer
    /// to hold its sound.
    pub(super) fn saved_copy_gone(&self) -> bool {
        (self.bench.session.recorder.as_ref()).is_some_and(Recorder::saved_copy_gone)
    }

    /// The user said the session's sound may go, or a rule they know throws
    /// it away: [`Self::let_go_of_sound`] deletes it. It holds for this
    /// recording alone.
    pub(super) fn may_let_go(&mut self) {
        let gone = self.saved_copy_gone();
        self.bench.keeping.let_go = self.recording_dir().map(|d| (d, gone));
    }

    /// Whether [`Self::may_let_go`] was said of this recording, with its
    /// take as it was last found: said while the take was there, it says
    /// nothing of the only copy left (#3897).
    pub(super) fn said_may_go(&self) -> bool {
        let gone = self.saved_copy_gone();
        let said = self.bench.keeping.let_go.as_ref();
        said.is_some_and(|(d, knew)| Some(d) == self.recording_dir().as_ref() && (*knew || !gone))
    }

    /// Let go of the session's own copy of its sound, for a new session.
    /// Its take is looked at first: sound it lacks that nobody was asked
    /// about, as a plan goes on to its next step, is kept for the next
    /// start to offer back ([`Self::exit_keeps`]).
    pub(super) fn let_go_of_sound(&mut self) {
        self.look_at_saved_copy();
        self.note_write_now();
        let answered = self.said_may_go();
        self.bench.keeping.let_go = None;
        if self.exit_keeps(answered) {
            applog::warn("sound its take lacks is kept for the next start");
            self.keep_test_so_far(true);
            self.bench.session.keep_recording();
        }
        self.bench.session.discard_recording();
        self.note_leaves();
    }

    /// The take's folder that held the hours gone from it, while the rest
    /// of the sound is still here: kept for the next start to offer back,
    /// whatever was answered, as no save can keep it (#4033).
    pub(super) fn rest_left(&self) -> Option<&Path> {
        (self.bench.session.recorder.as_ref()).and_then(Recorder::rest_left)
    }

    /// What a question about that sound says in place of its being thrown
    /// away (#4033).
    pub(super) fn rest_left_text(&self) -> Option<String> {
        self.rest_left().map(|from| {
            format!(
                "This sound can't be saved now. {HOURS_GONE} The rest of the sound is kept, and \
                 offered again at the next start. To save it all, put the take's folder back \
                 first: {}",
                from.display()
            )
        })
    }

    /// Refuse a save, saying why, when hours the session kept in its take
    /// alone are gone with it (Desmond on #2046): it can't be saved whole
    /// anywhere, and a save would fail part way. The first line is short
    /// enough for the status bar to show whole (Hugh 4 on #2055).
    pub(super) fn refuse_hours_gone(&mut self) -> bool {
        if self.saved_hours_reachable() {
            return false;
        }
        // The status bar says so too, not "Saved" beside it (#2052).
        self.look_at_saved_copy();
        let said = format!("This sound can't be saved\n{HOURS_GONE}");
        self.save_error(said, HOURS_GONE.into());
        true
    }

    /// Keep a guided test's finished positions beside its sound, in a
    /// session file as its take's, so a crash or a quit that can't ask
    /// leaves them as they were measured, never with the turns between
    /// (#4155): as each ends, and within a few seconds of a setting changed
    /// since, or `now`. A write that fails is tried again as soon (#4508). A
    /// save writes its own.
    pub(super) fn keep_test_so_far(&mut self, now: bool) {
        let done = (self.bench.test.guided.as_ref()).map_or(0, |t| t.stretches().len());
        let last = self.bench.keeping.test_kept.as_ref();
        let every = Duration::from_secs_f64(STREAM_EVERY_S);
        let due = last.is_none_or(|(at, n, _)| now || *n != done || at.elapsed() >= every);
        if !due || (done == 0 && last.is_none()) {
            return;
        }
        if done == 0 {
            return self.drop_test_so_far();
        }
        let text = toml::to_string_pretty(&self.take_manifest()).unwrap_or_default();
        let mut text = timegrapher_core::recorder::SO_FAR.to_string() + &text;
        let same = !now && last.is_some_and(|(_, _, t)| *t == text);
        // Said once, not each time it is tried again.
        let failing = last.is_some_and(|(_, _, t)| t.is_empty());
        if let Some(r) = self.bench.session.recorder.as_mut().filter(|_| !same) {
            // The sound it lists is on the disk first.
            let sound = r.flush().map_err(|e| e.to_string());
            let file = r.dir().join(MANIFEST);
            if let Err(e) = sound.and_then(|()| library::write_atomic(&file, text.as_bytes())) {
                text.clear();
                if !failing {
                    applog::warn(&format!("couldn't keep the test's positions so far: {e}"));
                }
            }
        }
        self.bench.keeping.test_kept = Some((Instant::now(), done, text));
    }

    /// That session file goes: its positions went, or a save writes its own,
    /// which the recorder refuses while one is there. One that can't go yet
    /// is tried again (#4508).
    pub(super) fn drop_test_so_far(&mut self) {
        if self.bench.keeping.test_kept.take().is_none() {
            return;
        }
        if let Some(r) = self.bench.session.recorder.as_ref() {
            let gone = std::fs::remove_file(r.dir().join(MANIFEST));
            if gone.is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
                self.bench.keeping.test_kept = Some((Instant::now(), 0, String::new()));
            }
        }
    }

    /// While a kept take is heard, add its sound since the last save to
    /// its folder every [`STREAM_EVERY_S`] of sound, quietly, so a crash
    /// or a power cut costs only seconds. A save that fails says so, and
    /// the next is tried a minute later. One refused because the take no
    /// longer holds hours it held alone is said once (#2061): it is looked
    /// at again each minute, quietly, and written into once it holds them.
    pub(super) fn stream_tick(&mut self) {
        if self.bench.keeping.saving.is_some()
            || !self.streams()
            || self.so_far_writing()
            || self.bench.session.unsaved_s() < STREAM_EVERY_S
        {
            return;
        }
        if let Some(t) = self.bench.keeping.stream_wait {
            if t.elapsed() < STREAM_RETRY {
                return;
            }
            let gone = self.saved_copy_gone();
            // Felix on #2063: only a write that would be refused waits on;
            // one the take's deletion alone stopped puts the take back.
            if gone && !self.saved_hours_reachable() {
                self.bench.keeping.stream_wait = Some(Instant::now());
                return;
            }
        }
        self.bench.keeping.stream_wait = None;
        self.save_again_as(Streamed::Yes);
        // Refused (its take's hours gone, say): not tried every frame.
        self.bench.keeping.stream_wait = self.bench.keeping.saving.is_none().then(Instant::now);
    }

    /// Keep in a Watch > New Watch…: the form, started with the take's
    /// calibre, beat rate and lift (#2122), and the keep once it is done,
    /// unless the keep would be refused, which is said before the form is
    /// filled in for nothing (Walter 11 on #2057, #2058).
    pub(super) fn keep_in_new_watch(&mut self) {
        if self.refuse_hours_gone() {
            return;
        }
        self.open_new_watch_form();
        if let Some(mut f) = self.watches_view.watch_form.take() {
            self.fill_from_take(&mut f.watch);
            self.watches_view.watch_form = Some(f);
        }
        self.bench.keeping.keep_after_form = true;
    }

    /// Whether every hour the session keeps in its take alone is still
    /// there (#2040). One gone with its take (deleted, or its sound
    /// removed) means the take can't be carried on whole, so Listen
    /// starts a new one rather than resuming.
    pub(super) fn saved_hours_reachable(&self) -> bool {
        self.bench
            .session
            .recorder
            .as_ref()
            .is_none_or(Recorder::hours_reachable)
    }

    /// Sound that was never saved opens with the calibre, escapement,
    /// lift angle, beat rate and position its session.json was written
    /// with as it was heard, as a saved take opens with its session
    /// file's (#2376, #2396). A value that can't stand keeps the default,
    /// the position the file's name; a file older than #2396 has no
    /// calibre, so opens with none.
    pub(super) fn put_recorded(&mut self, r: RecordedSetup, path: &Path) {
        let fresh = WatchSetup::default();
        // A renamed table row: `set_calibre` puts it under its name now.
        let calibre = r.calibre.unwrap_or_default();
        // Known as the calibre's lift, as picking it while listening gave.
        let lift_context = self
            .cal
            .lift(&calibre)
            .map_or(fresh.lift_context, |l| (l, true));
        let position = r
            .position
            .as_deref()
            .and_then(Position::from_name)
            .or_else(|| position_in_name(path))
            .unwrap_or(fresh.position);
        let lift_deg = r.lift_deg.unwrap_or(fresh.lift_deg);
        self.set_watch_setup(WatchSetup {
            calibre,
            escapement_set: r.escapement,
            lift_deg,
            lift_context,
            bph: r.bph,
            position,
            ..fresh
        });
        // Opened as a saved take opens: the Watch card shows them, so no
        // note says them again (Hugh on #2393).
        self.bench.keeping.open_note = None;
    }

    /// The positions of sound never saved that was moved as it recorded,
    /// from the moves its own `session.json` noted, read as a saved take's
    /// are ([`RecordedSetup::stretches`], #2397): each its own stretch,
    /// settled for the Settle set now, as saving it would have.
    /// Nothing while it stayed in one position, or with no such file; the
    /// position it started in is the file's, else its folder's name.
    /// `length_s` is the sound's whole length, where known.
    pub(super) fn recorded_positions(
        &self,
        path: &Path,
        length_s: Option<f64>,
    ) -> (Stretches, Vec<(f64, f64)>) {
        let Some(r) = timegrapher_core::recorder::recorded_setup(path) else {
            return Default::default();
        };
        let first = r
            .first_position
            .clone()
            .or_else(|| position_in_name(path).map(|p| p.code().to_string()));
        let entries = first.map_or_else(Vec::new, |f| {
            r.stretches(
                &f,
                self.bench.session.settle_len(),
                length_s.unwrap_or(f64::INFINITY),
            )
        });
        let m = timegrapher_core::session::Manifest::default();
        super::take_io::manifest_positions(&m, &entries, length_s, None)
    }
}

/// What was left in `scratch` from earlier sessions, oldest first: sound,
/// or a test's analysis kept in parts, leaving out any folder another
/// copy of the app is recording into now.
pub(super) fn kept_sounds(scratch: &Path) -> Vec<KeptSound> {
    let mut v: Vec<KeptSound> = std::fs::read_dir(scratch)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|d| !timegrapher_core::recorder::in_use(d))
        .filter_map(|dir| {
            let files: Vec<std::fs::DirEntry> = std::fs::read_dir(&dir).ok()?.flatten().collect();
            let has_sound = files.iter().any(|f| {
                let n = f.file_name().to_string_lossy().to_lowercase();
                n.ends_with(".wav") || n.ends_with(".flac")
            });
            let parts = !has_sound && checkpoint::only(&dir);
            if !has_sound && !parts {
                return None;
            }
            let about: Option<serde_json::Value> = std::fs::read(dir.join("session.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            let started = started_of(about.as_ref());
            let partial = !parts && about.as_ref().is_some_and(|a| hours_gone(&dir, a));
            if partial {
                if let Err(e) = mend_positions(&dir) {
                    applog::warn(&format!(
                        "couldn't bring {}'s positions to the sound left: {e}",
                        dir.display()
                    ));
                }
            }
            // Of a test kept in parts, as far as its parts reach; none
            // for one with hours missing, whose session file counts them.
            // Of sound, the sound on disk, its session file brought up to
            // it, never what that file last said (#2412, #2431).
            let duration_s = match (parts, partial) {
                (true, _) => checkpoint::length_s(&dir).ok(),
                (false, true) => None,
                (false, false) => mended_length(&dir),
            };
            let (streamed_to, take_lacks) = its_take(&dir);
            Some(KeptSound {
                started,
                duration_s,
                bytes: tree_bytes(&dir),
                streamed_to,
                take_lacks,
                parts,
                partial,
                device_id: (about.as_ref())
                    .and_then(|a| a["device_port"].as_str().or(a["device_id"].as_str()))
                    .map(str::to_string),
                dir,
            })
        })
        .collect();
    v.sort_by(|a, b| a.dir.cmp(&b.dir));
    v
}

/// The length of the sound left in `dir`, read from the sound, with its
/// `session.json` brought up to it so Open and a keep read the same
/// ([`timegrapher_core::recorder::mend_stopped`]). A session file that
/// can't be written leaves the length still read from the sound; none
/// when the sound can't be read.
fn mended_length(dir: &Path) -> Option<f64> {
    timegrapher_core::recorder::mend_stopped(dir).unwrap_or_else(|e| {
        applog::warn(&format!(
            "couldn't bring {}'s session file up to its sound: {e}",
            dir.display()
        ));
        timegrapher_core::recorder::sound_on_disk_s(dir)
    })
}

/// When a recording started, from its `session.json` (`about`), in this
/// computer's time, as takes are named: "2026-10-21 14.32"; as written,
/// marked UTC, when it can't be read.
pub(super) fn started_of(about: Option<&serde_json::Value>) -> Option<String> {
    let u = library::started_utc_of(about?)?;
    let u = u.as_str();
    Some(watches::local_minute(u).unwrap_or_else(|| {
        let at = u.get(..16).unwrap_or(u).replacen('T', " ", 1);
        format!("{} UTC", at.replace(':', "."))
    }))
}

/// How much a test kept in parts recorded, as the start notice and Open
/// say it (Hugh and Norm on #1806): the last part's end, never its run,
/// which the Power Reserve pane gives.
pub(super) fn recorded_text(s: f64) -> String {
    format!("recorded {}", power_reserve::run_text(s))
}

/// The bytes the files under `dir` take, its folders' included (a test's
/// parts are kept in one, Felix).
fn tree_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => tree_bytes(&e.path()),
            _ => e.metadata().map_or(0, |m| m.len()),
        })
        .sum()
}

/// Move the recording folder `dir` into `parent`, under its own name:
/// renamed, or onto another disk copied, its folders with it, each file
/// written to the disk, and only then removed. Returns where it went.
pub(super) fn move_kept(dir: &Path, parent: &Path) -> Result<PathBuf, String> {
    let name = dir.file_name().ok_or("The kept sound has no folder name")?;
    let to = library::unused_dir(parent, &name.to_string_lossy());
    timegrapher_core::recorder::remove_stale_lock(dir);
    // Where it has a session file, that holds a take's note.
    let noted = |to: PathBuf| {
        if let Err(e) = timegrapher_core::take_note::put_in_file(&to) {
            applog::warn(&format!("the note stays beside the sound: {e}"));
        }
        Ok(to)
    };
    if timegrapher_core::recorder::rename_settled(dir, &to).is_ok() {
        return noted(to);
    }
    match copy_tree(dir, &to) {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(dir);
            noted(to)
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&to);
            Err(format!("Couldn't move it to {}: {e}", parent.display()))
        }
    }
}

/// Copy the folder `from` to `to`, each file and folder written to the
/// disk (Felix).
pub(super) fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()))?;
            continue;
        }
        let mut r = std::fs::File::open(e.path())?;
        let mut w = std::fs::File::create(to.join(e.file_name()))?;
        std::io::copy(&mut r, &mut w)?;
        w.sync_all()?;
    }
    timegrapher_core::recorder::sync_folder(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::recorder::SessionInfo;

    /// Sound left by an app that stopped while its `session.json` said less
    /// than the sound (#2431: "0:17 long" for 1:32): the notice gives the
    /// sound on disk, and the session file says so too, for Open and a
    /// keep (#2412).
    #[test]
    fn the_unsaved_notice_gives_the_length_on_disk() {
        let base = std::env::temp_dir().join(format!("tg-app-ondisk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let info = SessionInfo {
            watch: String::new(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: None,
            device: "test".into(),
            sample_rate: 8000,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        let mut r = Recorder::start(&base, info).unwrap();
        let start = std::time::SystemTime::now();
        for s in 0..92 {
            r.write(&timegrapher_core::capture::Block {
                samples: vec![0.1; 8000],
                at: start + Duration::from_secs(s),
            })
            .unwrap();
        }
        let dir = r.dir().to_path_buf();
        drop(r);
        // As the file stood seconds into the take.
        let record = dir.join("session.json");
        let mut about: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
        about["duration_s"] = serde_json::json!(17.0);
        std::fs::write(&record, about.to_string()).unwrap();

        let kept = kept_sounds(&base);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(kept[0].duration_s, Some(92.0), "{kept:?}");
        assert!(
            kept[0].notice().contains(", 1:32 long,"),
            "{}",
            kept[0].notice()
        );
        let mended: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
        assert_eq!(mended["duration_s"].as_f64(), Some(92.0));

        // Sound that can't be read gives no length, not the file's.
        std::fs::write(dir.join("audio-001.wav"), b"RIFF").unwrap();
        let kept = kept_sounds(&base);
        assert_eq!(kept[0].duration_s, None, "{kept:?}");
        assert!(!kept[0].notice().contains(" long"), "{}", kept[0].notice());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Kept sound moved while a virus scan holds it is waited for, not
    /// copied, which would make its files anew (#4258).
    #[cfg(windows)]
    #[test]
    fn kept_sound_held_open_for_a_moment_is_moved_not_copied() {
        let base = std::env::temp_dir().join(format!("otg-kept-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (dir, to) = (base.join("kept"), base.join("mine"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        let sound = dir.join("audio-001.wav");
        std::fs::write(&sound, "sound").unwrap();
        let made = |p: &Path| std::fs::metadata(p).unwrap().created().unwrap();
        let first = made(&sound);
        let held = crate::settings_file::tests::held_for_a_moment(&sound, 1);
        let moved = move_kept(&dir, &to).unwrap();
        held.join().unwrap();
        assert_eq!(made(&moved.join("audio-001.wav")), first);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
