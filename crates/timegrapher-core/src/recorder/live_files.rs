//! Names in the live directory can change while a snapshot is queued.
//! Only the recorder's converter may replace its writer's WAV with FLAC.
use super::plan_copy::{check_folder, open_folder, same};
use super::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub(super) struct LiveFiles {
    folder: Arc<File>,
    files: Arc<Mutex<BTreeMap<PathBuf, File>>>,
}

impl LiveFiles {
    pub(super) fn new(dir: &Path, clock: &File) -> io::Result<Self> {
        let live = Self {
            folder: open_folder(dir)?,
            files: Default::default(),
        };
        live.remember(dir.join(take::CLOCK_LOG), clock)?;
        Ok(live)
    }

    pub(super) fn remember(&self, path: PathBuf, file: &File) -> io::Result<()> {
        self.files.lock().unwrap().insert(path, file.try_clone()?);
        Ok(())
    }

    fn check(&self, path: &Path, file: &File) -> io::Result<()> {
        let files = self.files.lock().unwrap();
        let dir = path.parent().unwrap();
        check_folder(&self.folder, dir)?;
        let invalid = || io::Error::other("the live recording file changed");
        if let Some(writer) = files.get(path) {
            regular_file(path)?;
            if same(writer, file)? && same(writer, &File::open(path)?)? {
                return Ok(());
            }
        }
        Err(invalid())
    }

    pub(super) fn snapshot(&self, f: &PendingFile) -> io::Result<()> {
        if f.held_from.is_some() {
            return Ok(());
        }
        let file = f.held.as_ref().or(f.opened.as_ref()).unwrap();
        if is_sound(&f.source.file_name().unwrap_or_default().to_string_lossy())
            || f.source.ends_with(take::CLOCK_LOG)
        {
            self.check(&f.source, file)?;
        } else {
            regular_file(&f.source)?;
            if !same(file, &File::open(&f.source)?)? {
                return Err(io::Error::other("a live companion file changed"));
            }
        }
        Ok(())
    }

    pub(super) fn recheck(&self, f: &PendingFile) -> io::Result<()> {
        // A queued snapshot has already proved ownership of its open
        // handle. The converter may have finished in the meantime.
        match self.snapshot(f) {
            Err(_) if crate::flac::is_wav(&f.source) && !f.source.try_exists()? => {
                let flac = crate::flac::flac_path(&f.source);
                self.check(&flac, &File::open(&flac)?)
            }
            result => result,
        }
    }

    pub(super) fn remove(&self, path: &Path) -> io::Result<()> {
        self.check(path, &File::open(path)?)?;
        fs::remove_file(path)?;
        self.files.lock().unwrap().remove(path);
        Ok(())
    }

    pub(super) fn convert(&self, wav: &Path) -> io::Result<PathBuf> {
        let source = File::open(wav)?;
        self.check(wav, &source)?;
        let dir = wav.parent().unwrap();
        let flac = crate::flac::flac_path(wav);
        let name = flac.file_name().unwrap();
        // An occupied partial name may be another conversion in
        // progress. Never write through it or supersede its output.
        let part = flac.with_extension("flac.part");
        fs::create_dir(&part)?;
        let mut update = SaveUpdate::in_folder(part, dir)?;
        let staged = update.staged.join(name);
        crate::flac::encode_wav_file(&source, &staged).map_err(io::Error::other)?;
        self.check(wav, &source)?;
        update
            .plan
            .install_file(name, &staged, &flac, &mut |_, _| Ok(()))?;
        let out = File::open(&flac)?;
        sync_folder(dir)?;
        if !update.plan.owns(name, &flac)? {
            return Err(io::Error::other("the converted FLAC was replaced"));
        }
        self.remember(flac.clone(), &out)?;
        self.remove(wav)?;
        Ok(flac)
    }
}
