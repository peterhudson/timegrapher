//! While a test plan waits for its next step: whether the station's
//! microphone is still plugged in, looked at now and then (#4245), as its
//! stand is ([`super::stand_watch`], #3863).

use super::*;
use recording::inputs;
use std::sync::mpsc::{Receiver, TryRecvError};
use timegrapher_core::stand::pairing::{MIC_GONE_LIST_EVERY_S, MIC_LIST_EVERY_S};

/// The look under way for one bench's microphone, when the last was begun,
/// and whether it found the microphone gone.
#[derive(Default)]
pub(super) struct MicWatch {
    looked: Option<Instant>,
    look: Option<Receiver<Option<Vec<InputDevice>>>>,
    gone: bool,
}

impl TimegrapherApp {
    /// Each frame of each bench.
    pub(super) fn follow_plan_mic(&mut self) {
        let i = self.bench.station;
        // One its card listens on is there, and may be left out of a list.
        let listens = self.scopes.own(i).is_some();
        let waits = !listens && self.plan_awaits_step();
        if !waits || self.station_mic(i).is_none() {
            self.bench.test.mic_watch = MicWatch::default();
            return;
        }
        let watch = &mut self.bench.test.mic_watch;
        let every = match watch.gone {
            true => MIC_GONE_LIST_EVERY_S,
            false => MIC_LIST_EVERY_S,
        };
        if watch.look.is_none() && stand_watch::due(watch.looked, Duration::from_secs_f64(every)) {
            watch.looked = Some(Instant::now());
            watch.look = Some(stand_watch::aside(|| inputs::list().ok()));
        }
        let Some(rx) = watch.look.take() else {
            return;
        };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => watch.look = Some(rx),
            Ok(Some(listed)) => {
                // Followed to the port it is in now, as the step would open it.
                self.follow_inputs(listed);
                self.bench.test.mic_watch.gone = !self.mic_listed(i);
            }
            // Not listed: nothing is known against it.
            Ok(None) | Err(TryRecvError::Disconnected) => {}
        }
    }

    /// Whether station `i`'s microphone was there when the inputs were last
    /// listed.
    fn mic_listed(&self, i: usize) -> bool {
        self.station_mic(i).is_some_and(|mic| {
            let kept = (self.stands.pairing).mic_kept(mic, self.stations[i].mic_sure);
            let is_it = |d: &InputDevice| d.id == kept || inputs::kept_id(&d.id) == kept;
            self.bench.recording.devices.iter().any(is_it)
        })
    }

    /// That the microphone the plan's next step listens to isn't connected,
    /// while the plan waits to start it.
    pub(super) fn plan_mic_gone(&self) -> Option<String> {
        if !self.bench.test.mic_watch.gone || !self.plan_awaits_step() {
            return None;
        }
        let mic = format!("{}'s microphone", self.station_title(self.bench.station));
        Some(timegrapher_core::plan::words::not_connected(
            &mic,
            self.plan_step()?,
        ))
    }

    /// What the plan's next step needs and isn't connected, its stand, its
    /// microphone or both, while the plan waits to start it.
    pub(super) fn plan_needs_gone(&self) -> Option<String> {
        let gone = [self.plan_stand_gone(), self.plan_mic_gone()];
        gone.into_iter().flatten().reduce(|a, b| format!("{a} {b}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::card_turn::tests::found;
    use crate::app::plan_run::tests::{bench, H, T0};
    use crate::app::recording::inputs::{PLUGGED_IN, PORTS};
    use timegrapher_core::plan::{Plan, Step, Wind};

    fn later(a: &mut TimegrapherApp) {
        a.bench.test.mic_watch.looked = None;
        a.follow_plan_mic();
    }

    /// The microphone unplugged while a plan waits a day for its next step
    /// is said then, on the pane and the status bar; plugged in again, the
    /// line goes (#4245).
    #[test]
    fn a_microphone_unplugged_while_a_plan_waits_is_said() {
        const GONE: &str = "Station 1's microphone isn't connected. Step 2 needs it.";
        let steps = [Wind::FullWind, Wind::DayAfter].map(Step::positions_test);
        let plan = Plan {
            name: "Waits".into(),
            steps: steps.to_vec(),
        };
        let mic = InputDevice {
            id: "alsa:hw:CARD=Own,DEV=0".into(),
            name: "Own".into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut b = bench("mic-unplugged", &[plan]);
        b.app.stands.lister = |ids| ids.iter().map(found).collect();
        b.app.list_stands();
        let at = |port: u8| PORTS.set(vec![(mic.id.clone(), format!("alsa:usb:1-{port},DEV=0"))]);
        at(1);
        PLUGGED_IN.set(vec![mic.clone()]);
        b.app.rescan();
        b.app.bench.recording.device = Some(mic.id.clone());
        b.app.start_plan_at(T0);
        b.until(T0, "the first test began", |a| a.guided_running());
        PLUGGED_IN.set(Vec::new());
        later(&mut b.app);
        assert_eq!(b.app.plan_mic_gone(), None, "a step is under way");
        PLUGGED_IN.set(vec![mic.clone()]);
        b.end_test(0, T0 + H);
        assert!(b.app.plan_awaits_step());
        later(&mut b.app);
        assert_eq!(b.app.plan_waits(), None, "still plugged in");

        PLUGGED_IN.set(Vec::new());
        b.app.follow_plan_mic();
        assert_eq!(b.app.plan_waits(), None, "not every frame");
        later(&mut b.app);
        assert_eq!(b.app.plan_waits(), Some((GONE.into(), false)));
        assert!(b.app.running_rows().unwrap().warns);
        let words = b.app.status_words();
        assert!(words.ends_with(&format!(" · {GONE}")), "{words}");

        // Inputs that can't be listed say nothing against that.
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(None).unwrap();
        b.app.bench.test.mic_watch.look = Some(rx);
        b.app.follow_plan_mic();
        assert_eq!(b.app.plan_waits(), Some((GONE.into(), false)));

        // With the stand gone too, both are said.
        let listed = b.app.stands.connected.replace(Vec::new());
        let both = format!("Station 1's stand isn't connected. Step 2 needs it. {GONE}");
        assert_eq!(b.app.plan_waits(), Some((both, false)));
        b.app.stands.connected = listed;

        // Plugged in again, at another port: the one the step would open.
        at(2);
        PLUGGED_IN.set(vec![mic.clone()]);
        later(&mut b.app);
        assert_eq!(b.app.plan_waits(), None);
        let opens = b.app.mic_to_open(0);
        assert_eq!(opens.as_deref(), Some("alsa:usb:1-2,DEV=0"));

        // Gone from there, another input is not taken for it.
        let mut other = mic.clone();
        other.id = "alsa:hw:CARD=Other,DEV=0".into();
        PLUGGED_IN.set(vec![other]);
        PORTS.set(Vec::new());
        later(&mut b.app);
        assert_eq!(b.app.plan_waits(), Some((GONE.into(), false)));
        assert_eq!(b.app.station_mic(0), Some(mic.id.as_str()));
    }
}
