//! Saving marks and preparing session manifests for takes.

use super::*;

impl TimegrapherApp {
    /// A recording opened from disk whose masked stretches or positions
    /// have changed since it was opened or last saved to.
    pub(super) fn marks_unsaved(&self) -> bool {
        self.masks_changed() || self.positions_changed()
    }

    /// A recording opened from disk whose masked stretches have changed
    /// since it was opened or last saved to.
    fn masks_changed(&self) -> bool {
        let t = &self.bench.take;
        !self.bench.session.mic() && t.opened_masks.as_ref().is_some_and(|m| *m != t.masked)
    }

    /// A recording opened from disk whose positions have been painted
    /// since it was opened or last saved to.
    fn positions_changed(&self) -> bool {
        !self.bench.session.mic()
            && self
                .bench
                .take
                .opened_positions
                .as_ref()
                .is_some_and(|p| *p != self.positions_now())
    }

    /// The positions of the recording opened from disk as its session
    /// file lists them: one entry per stretch in one position, from the
    /// end of its settling to the next change, in seconds into the
    /// recording, keeping any limit on the final measurement.
    fn opened_entries(&self) -> Entries {
        entries_of(
            &self.bench.session.position_spans(self.bench.take.position),
            &self.bench.session.settles(),
            self.bench.session.position_end,
        )
    }

    /// The positions shown and their settling, and those recorded under
    /// any painting, as the session has them now.
    pub(super) fn positions_now(&self) -> Layers {
        (
            (self.bench.session.stretches(), self.bench.session.settles()),
            self.bench.session.recorded(),
        )
    }

    /// The positions as recorded under the painting of the recording
    /// opened from disk, as [`Self::opened_entries`] lists those shown;
    /// empty while nothing painted shows.
    fn opened_recorded(&self) -> Vec<RecordedPosition> {
        let Some((stretches, settles)) = self.bench.session.recorded() else {
            return Vec::new();
        };
        let spans: Vec<(f64, f64, Position)> = (0..stretches.len())
            .map(|i| {
                let (a, p) = stretches[i];
                let b = stretches.get(i + 1).map_or(f64::INFINITY, |s| s.0);
                (if i == 0 { f64::NEG_INFINITY } else { a }, b, p)
            })
            .collect();
        entries_of(&spans, &settles, self.bench.session.position_end)
            .into_iter()
            .map(|(start_s, end_s, position)| RecordedPosition {
                position,
                start_s,
                end_s,
            })
            .collect()
    }

    /// Save the masked stretches of the recording opened from disk to its
    /// session file, so they come back when it is opened again. A take's
    /// session file keeps everything else it says, comments too, and only
    /// its `masked` changes on the entries for what was opened. A lone file,
    /// or a folder with no session file, gets a new one, as a take
    /// recorded here with the same settings would have, which makes its
    /// folder a take; refused where the folder holds other recordings.
    pub(super) fn save_marks(&mut self) {
        let path = PathBuf::from(&self.bench.keeping.opened_path);
        if self.moving_refuses(&path) {
            return;
        }
        let masked: Vec<[f64; 2]> = self
            .bench
            .take
            .masked
            .iter()
            .map(|&(a, b)| [a, b])
            .collect();
        let positions = self.positions_changed().then(|| self.opened_entries());
        let what = match (self.masks_changed(), positions.is_some()) {
            (true, true) => "the masked stretches and the positions",
            (false, true) => "the positions",
            _ => "the masked stretches",
        };
        let saved = match read_manifest(&path) {
            Ok(Some(_)) => {
                save_marks_to_take(&path, &masked, positions.as_ref(), &self.opened_recorded())
            }
            Ok(None) => self.new_take_file(&path, &masked),
            Err(e) => Err(e),
        };
        match saved {
            Ok(file) => {
                self.bench.take.opened_masks = Some(self.bench.take.masked.clone());
                self.bench.take.opened_positions = Some(self.positions_now());
                self.info_msg(format!("Saved {what} to {}.", file.display()));
                // A take in a watch: its row in the Watches view reads what
                // was saved.
                self.scan_library();
            }
            Err(e) => self.error(format!("Couldn't save {what}: {e}")),
        }
    }

    /// A new session file for `path`, a lone file or a folder with none,
    /// listing it with `masked`: what saving a take recorded here writes.
    fn new_take_file(&self, path: &Path, masked: &[[f64; 2]]) -> Result<PathBuf, String> {
        // The whole folder, as the recorder lists a take's sound: a lone
        // file is the whole of its folder's take (see `lists`).
        let dir = take_dir(path)
            .ok_or_else(|| format!("{} has no folder", path.display()))?
            .to_path_buf();
        let file = ".".to_string();
        let target = dir.join(MANIFEST);
        if target.exists() {
            return Err(format!(
                "{} doesn't list {}, so it is left as it is.",
                target.display(),
                capture_label(path)
            ));
        }
        if !path.is_dir() {
            let others = recordings_in(&dir)?
                .into_iter()
                .filter(|f| f.file_name() != path.file_name())
                .count();
            if others > 0 {
                return Err(format!(
                    "saving them makes {} a take of {} alone, but it holds {others} other {}. \
                     Move the recording into a folder of its own first.",
                    dir.display(),
                    capture_label(path),
                    if others == 1 {
                        "recording"
                    } else {
                        "recordings"
                    }
                ));
            }
        }
        let mut m = self.manifest_header();
        m.recordings = self
            .opened_entries()
            .into_iter()
            .map(|(start_s, end_s, code)| RecordingEntry {
                file: file.clone(),
                position: Some(code),
                start_s,
                end_s,
                settle_s: Some(0.0),
                masked: masked.to_vec(),
                ..Default::default()
            })
            .collect();
        m.recorded = self.opened_recorded();
        let text = toml::to_string_pretty(&m).map_err(|e| e.to_string())?;
        write_replacing(&target, &text)?;
        Ok(target)
    }

    /// The session file for the take being kept: the watch, its calibre
    /// (with the wheels of a custom one), the lift angle and beat rate, and
    /// one entry per stretch in one position, in seconds into the sound
    /// saved, which `timegrapher session` reads as well. Each entry starts
    /// once its position has settled, and says `settle_s = 0` so that
    /// nothing is skipped twice: the command line reads the seconds the
    /// app's table read.
    pub(super) fn take_manifest(&self) -> Manifest {
        let mut m = self.manifest_header();
        // The stretches masked out, in the saved sound's own time. Every
        // entry lists them all, so each comes back when the take is
        // opened, even one in a settling gap; `timegrapher session`
        // counts only the part inside an entry's stretch.
        let masked: Vec<[f64; 2]> = self
            .bench
            .take
            .masked
            .iter()
            .filter_map(|&(a, b)| {
                Some([
                    self.bench.session.audio_of(a)?,
                    self.bench.session.audio_of(b)?,
                ])
            })
            .filter(|m| m[1] > m[0])
            .collect();
        // The positions in the saved sound's own time (the sound leaves
        // out the pauses the session's clock counts), and the wind (#1665).
        let wind_h = self.entry_wind_h();
        m.recordings = self
            .bench
            .session
            .take_ranges()
            .into_iter()
            .map(|(start_s, end_s, code)| RecordingEntry {
                file: ".".into(),
                position: Some(code),
                wind_h,
                clock: Some("clock.csv".into()),
                start_s,
                end_s,
                settle_s: Some(0.0),
                masked: masked.clone(),
                ..Default::default()
            })
            .collect();
        // A Positions Test's own stretches (after its settling, for its
        // measuring time), so `timegrapher session` reads the seconds its
        // table showed.
        // A Complication Test's stretches say which is Off and which On,
        // so its results come back when the take is opened (#1620).
        let step = |i: usize| {
            self.bench
                .test
                .guided
                .as_ref()
                .filter(|t| t.kind == guided::Kind::Complication)
                .and_then(|_| timegrapher_core::complication::ORDER.get(i))
                .map(|s| s.saved_name().to_string())
        };
        let test: Vec<RecordingEntry> = self
            .bench
            .test
            .guided
            .as_ref()
            .map_or(&[][..], |t| t.stretches())
            .iter()
            .enumerate()
            .filter_map(|(i, &(pos, from, to))| {
                let (start_s, end_s) = (
                    self.bench.session.audio_of(from)?,
                    self.bench.session.audio_of(to)?,
                );
                Some(RecordingEntry {
                    complication: step(i),
                    file: ".".into(),
                    position: Some(pos.code().to_string()),
                    wind_h,
                    clock: Some("clock.csv".into()),
                    start_s: Some(start_s),
                    end_s: Some(end_s),
                    settle_s: Some(0.0),
                    masked: masked.clone(),
                    ..Default::default()
                })
            })
            .collect();
        if test.is_empty() {
            // What was recorded under any painting, in the sound's time.
            m.recorded = self
                .bench
                .session
                .recorded_ranges()
                .unwrap_or_default()
                .into_iter()
                .map(|(start_s, end_s, position)| RecordedPosition {
                    position,
                    start_s,
                    end_s,
                })
                .collect();
        } else {
            m.recordings = test;
        }
        m
    }

    /// What a take's session file says about the watch: its name, calibre
    /// (with the wheels of a custom one), beat rate and lift angle, and
    /// whether that lift was chosen or assumed.
    pub(super) fn manifest_header(&self) -> Manifest {
        let mut m = Manifest {
            watch: (!self.bench.take.watch.trim().is_empty())
                .then(|| self.bench.take.watch.trim().to_string()),
            calibre: (!self.bench.take.calibre.is_empty()).then(|| self.bench.take.calibre.clone()),
            // On Auto, a guided test's take names the rate its positions
            // were measured at, not the one heard at the save (#2375).
            bph: self.bench.take.bph.or_else(|| self.guided_bph()),
            lift: Some(self.bench.take.lift_deg),
            lift_known: Some(self.lift_known()),
            escapement: self.bench.take.escapement_set,
            usb_whine: (!self.bench.take.usb_whine.is_off()).then_some(self.bench.take.usb_whine),
            plan_run: self.bench.take.plan_link.clone(),
            ..Default::default()
        };
        if let Some(w) = self.cal.custom_wheels(&self.bench.take.calibre) {
            m.wheels = w.into_iter().collect();
        }
        m
    }
}

/// The session file's entries for `spans` (start, end, position) and the
/// settling that begins them: one per stretch, from the end of its
/// settling to the next change, up to the final measuring end.
fn entries_of(
    spans: &[(f64, f64, Position)],
    settles: &[(f64, f64)],
    limit: timegrapher_core::take::PositionEnd,
) -> Entries {
    let one = spans.len() == 1;
    spans
        .iter()
        .enumerate()
        .map(|(i, &(a, b, p))| {
            let a = if i == 0 { 0.0 } else { a };
            let start = settles
                .iter()
                .find(|s| (s.0 - a).abs() < 1e-6)
                .map_or(a, |s| s.1);
            let (start, end) = limit.entry(start, b, one);
            (start, end, p.code().to_string())
        })
        .collect()
}
