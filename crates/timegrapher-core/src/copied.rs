//! How far a copy has got: counted by the thread that writes it, read by
//! the one that shows it (#4660).

use std::fs::File;
use std::io::{self, Read};
use std::sync::atomic::{AtomicU64, Ordering};

/// How much is copied between two counts: small enough for a bar to move,
/// large enough that the system's own fast copy still does the work.
const PART: u64 = 4 << 20;

/// Bytes copied so far, of all there are to copy. The first never goes
/// down, and is the second once everything is copied. What turns out to be
/// at the copy's place already is taken off the second.
#[derive(Debug, Default)]
pub struct Copied {
    done: AtomicU64,
    all: AtomicU64,
}

impl Copied {
    /// A copy of `all` bytes, none of them copied yet.
    pub(crate) fn of(all: u64) -> Self {
        Self {
            done: AtomicU64::new(0),
            all: AtomicU64::new(all),
        }
    }

    /// The bytes copied so far, and all of them.
    pub fn so_far(&self) -> (u64, u64) {
        let done = self.done.load(Ordering::Relaxed);
        let all = self.all.load(Ordering::Relaxed);
        (done.min(all), all)
    }

    /// `done` bytes are copied, unless more were counted already.
    pub(crate) fn reach(&self, done: u64) {
        self.done.fetch_max(done, Ordering::Relaxed);
    }

    /// There are `all` bytes to copy.
    pub(crate) fn set_all(&self, all: u64) {
        self.all.store(all, Ordering::Relaxed);
    }

    /// Copy up to `len` bytes of `from`, from where it stands, to `to`,
    /// counted on from `before` a part at a time. The bytes copied: fewer
    /// where `from` ends first.
    pub(crate) fn copy(
        &self,
        from: &File,
        to: &mut File,
        len: u64,
        before: u64,
    ) -> io::Result<u64> {
        let mut done = 0;
        while done < len {
            match io::copy(&mut from.take((len - done).min(PART)), to)? {
                0 => break,
                n => done += n,
            }
            self.reach(before + done);
        }
        Ok(done)
    }
}

/// Each count of bytes copied that another thread reads of `count` while
/// `f` runs.
#[cfg(test)]
pub(crate) fn seen_during(count: &Copied, f: impl FnOnce()) -> Vec<u64> {
    let over = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        let seen = s.spawn(|| {
            let mut seen = vec![count.so_far().0];
            while !over.load(Ordering::Relaxed) {
                let (done, all) = count.so_far();
                assert!(done <= all, "{done} of {all}");
                if seen.last() != Some(&done) {
                    seen.push(done);
                }
                std::thread::yield_now();
            }
            seen
        });
        f();
        over.store(true, Ordering::Relaxed);
        seen.join().unwrap()
    })
}
