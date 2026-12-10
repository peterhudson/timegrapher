//! Work that waits on the computer's sound system, done on a thread of
//! its own so the window never waits with it (#2698).
//!
//! Opening an input or an output asks the sound server, which can take up
//! to core's [`timegrapher_core::capture::START_WAIT_S`] to answer, or
//! not answer at all. Done on the window's frame, the window stops for
//! that long. Here the frame starts the work, draws on, and takes the
//! answer on a later frame. Letting go of an [`Away`] before it answers
//! leaves what it makes to be dropped on its own thread, as it comes. An
//! answer already sent but not yet taken is dropped with the [`Away`],
//! on the thread that lets it go.

use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Work under way on a thread of its own, and its answer once it comes.
pub(crate) struct Away<T> {
    rx: Receiver<T>,
    /// Why there is no thread: it couldn't be started.
    unstarted: Option<String>,
}

impl<T: Send + 'static> Away<T> {
    /// Run `work` on a new thread called `name`.
    pub(crate) fn run(name: &str, work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                // Refused once nothing waits: what `work` made goes here.
                let _ = tx.send(work());
            });
        Away {
            rx,
            unstarted: spawned.err().map(|e| e.to_string()),
        }
    }
}

impl<T> Away<T> {
    /// Answered already, with `answer`.
    #[cfg(test)]
    pub(crate) fn answered(answer: T) -> Self {
        let (tx, rx) = channel();
        let _ = tx.send(answer);
        Away {
            rx,
            unstarted: None,
        }
    }

    /// Answered by what comes on `rx`: for a test to answer when it
    /// chooses.
    #[cfg(test)]
    pub(crate) fn on(rx: Receiver<T>) -> Self {
        Away {
            rx,
            unstarted: None,
        }
    }

    /// The answer, once it has come; none while the work goes on. An
    /// error when its thread couldn't start, or ended without one.
    pub(crate) fn answer(&self) -> Option<Result<T, String>> {
        match self.rx.try_recv() {
            Ok(v) => Some(Ok(v)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(match &self.unstarted {
                Some(e) => format!("a thread to do it couldn't start: {e}"),
                None => "the thread doing it stopped without an answer".to_string(),
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// Wait up to 10 s for `away` to answer.
    fn waited<T>(away: &Away<T>) -> Option<Result<T, String>> {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(10) {
            if let Some(a) = away.answer() {
                return Some(a);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    /// The caller carries on while the work waits, and takes its answer
    /// once it comes; work that never answers never holds it.
    #[test]
    fn the_caller_never_waits_on_the_work() {
        let (go, wait) = channel::<()>();
        let t = Instant::now();
        let away = Away::run("test work", move || {
            let _ = wait.recv();
            7
        });
        assert!(away.answer().is_none(), "no answer before the work ends");
        assert!(t.elapsed() < Duration::from_secs(1));
        go.send(()).unwrap();
        assert_eq!(waited(&away), Some(Ok(7)));
        // Answered once: once the thread has let go, asking again says it
        // ended. It lets go just after it answers, so wait for that (#3092).
        assert_eq!(waited(&away).map(|r| r.is_err()), Some(true));
    }

    /// What is made after the caller let go is dropped on the work's own
    /// thread, at once.
    #[test]
    fn what_comes_after_the_caller_let_go_is_dropped() {
        struct Probe(Arc<AtomicBool>);
        impl Drop for Probe {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let dropped = Arc::new(AtomicBool::new(false));
        let (go, wait) = channel::<()>();
        let made = dropped.clone();
        let away = Away::run("test work", move || {
            let _ = wait.recv();
            Probe(made)
        });
        drop(away);
        go.send(()).unwrap();
        let t = Instant::now();
        while !dropped.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(dropped.load(Ordering::SeqCst));
    }

    /// Work that ends without an answer says so, rather than waiting on.
    #[test]
    fn work_that_ends_without_an_answer_says_so() {
        let away: Away<u8> = Away::run("test work", || panic!("no answer"));
        let a = waited(&away).expect("an answer");
        assert_eq!(
            a,
            Err("the thread doing it stopped without an answer".to_string())
        );
    }
}
