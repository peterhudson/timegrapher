//! The window closed while something is still being written: what it waits
//! for, how far that is, and Stay Open (#4660).

use super::*;

/// What a close waits for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Written {
    /// A take's sound, saved.
    Take,
    /// A take, copied into a watch.
    Copy,
    /// The Positions Test session document being exported.
    Json,
    /// The Watches folder, moved.
    Watches,
    /// A watch report, made and saved.
    Report,
}

impl Written {
    /// The window's title and words, and what Stay Open's hover says.
    fn words(self) -> [&'static str; 3] {
        match self {
            Self::Take => [
                "Saving…",
                "Open Timegrapher closes once the take is saved.",
                "The save carries on",
            ],
            Self::Copy => [
                "Copying a Take…",
                "Open Timegrapher closes once the take is copied.",
                "The copy carries on",
            ],
            Self::Json => [
                "Saving JSON…",
                "Open Timegrapher closes once the Positions Test is exported.",
                "The export carries on",
            ],
            Self::Watches => [
                "Moving Your Watches…",
                "Open Timegrapher closes once they are moved.",
                "The move carries on",
            ],
            Self::Report => [
                "Making a Watch Report…",
                "Open Timegrapher closes once the report is saved.",
                "The report carries on",
            ],
        }
    }
}

impl TimegrapherApp {
    /// What is still being written on any tab, the one on show first, and
    /// how far it is: a move of the Watches folder, then a save, then a copy
    /// into a watch, then JSON, then a watch report. A take still recorded into
    /// on another tab isn't one:
    /// quitting stops it, and saves it whole ([`Self::bench_exit`]).
    pub(super) fn written(&self) -> Option<(Written, Option<(u64, u64)>)> {
        if self.library_moving.is_some() {
            return Some((Written::Watches, Some(self.library_copied.so_far())));
        }
        let saves = |k: &keeping::Keeping| {
            let s = k.saving.as_ref();
            s.is_some_and(|s| s.streamed == Streamed::No) || !k.after_save.is_empty()
        };
        let here = self.bench.keeping.saving.is_some().then_some(&self.bench);
        if let Some(b) = here.or(self.benches().find(|b| saves(&b.keeping))) {
            return Some((Written::Take, b.keeping.save_so_far()));
        }
        let add = self.benches().find_map(|b| b.keeping.take_add.as_ref());
        if let Some(a) = add {
            return Some((Written::Copy, Some(a.progress())));
        }
        if self.benches().any(|b| b.keeping.positions_json.is_some()) {
            return Some((Written::Json, None));
        }
        (!self.watches_view.reports.is_empty()).then_some((Written::Report, None))
    }

    /// Whether the window closes by itself once nothing is being written.
    fn closing(&self) -> bool {
        self.benches().any(|b| b.keeping.close_after_save)
    }

    /// Whether the window closes now: it was asked to, and what it waited
    /// for is all written.
    pub(super) fn closes_after_save(&self) -> bool {
        self.closing() && self.written().is_none()
    }

    /// The window's close asked for while something is being written: it
    /// waits, in place of any other question. Quit's own goes on by itself.
    pub(super) fn close_once_written(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if self.confirm != Some(Confirm::Quit) {
            self.question_off();
            self.bench.keeping.close_after_save = true;
        }
    }

    /// The window's close asked for no longer waits.
    pub(super) fn no_close_waits(&mut self) {
        self.bench.keeping.close_after_save = false;
        for b in &mut self.hidden {
            b.keeping.close_after_save = false;
        }
    }

    /// A close that waited is called off, by Stay Open or by what it waited
    /// for failing: the next one asks again. Whether one waited.
    pub(super) fn stay_open(&mut self) -> bool {
        let waited = self.closing();
        if waited {
            self.no_close_waits();
            self.may_close = false;
        }
        waited
    }

    /// The question up goes, its answer Cancel.
    pub(super) fn question_off(&mut self) {
        self.confirm = None;
        self.station_removing = None;
        self.bench.test.guided_after_ask = None;
    }

    /// The window shown while a close waits.
    pub(super) fn closing_dialog(&mut self, ctx: &egui::Context) {
        if !self.closing() {
            return;
        }
        if let Some((what, so_far)) = self.written() {
            let [title, text, stay] = what.words();
            if written_dialog(ctx, title, text, so_far, ("Stay Open", stay)) {
                self.stay_open();
            }
        }
    }

    /// The question before throwing away unsaved sound, while a save is
    /// written: Quit's is the window a close waits in.
    pub(super) fn confirm_saving_dialog(&mut self, ctx: &egui::Context) {
        let [title, closes, carries_on] = Written::Take.words();
        let (text, button) = match self.confirm {
            Some(Confirm::Quit) => (closes, ("Stay Open", carries_on)),
            _ => (
                "The sound so far is being copied into its take. This carries on once it is saved.",
                ("Cancel", "Stay here; the save carries on"),
            ),
        };
        let so_far = self.bench.keeping.save_so_far();
        if written_dialog(ctx, title, text, so_far, button) {
            self.question_off();
        }
    }
}

/// The sheet shown while something is written: its `title` and `text`, a
/// bar of the bytes copied, and its one `button`, with its hover. Whether
/// that was pressed.
fn written_dialog(
    ctx: &egui::Context,
    title: &str,
    text: &str,
    so_far: Option<(u64, u64)>,
    button: (&'static str, &'static str),
) -> bool {
    // Nothing is counted yet at first. All copied, the files are checked
    // and put in place.
    let (part, under) = match so_far {
        None | Some((_, 0)) => (0.0, String::new()),
        Some((done, all)) if done < all => {
            (done as f32 / all as f32, take_add::so_far_words(done, all))
        }
        Some(_) => (1.0, "Checking…".to_string()),
    };
    let mut pressed = false;
    theme::sheet(egui::Id::new("confirm")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.label(RichText::new(title).font(theme::semibold(15.0)));
        ui.add_space(4.0);
        ui.label(text);
        ui.add_space(8.0);
        ui.scope(|ui| {
            // The bar's empty part, seen on the sheet's own ground.
            ui.visuals_mut().extreme_bg_color = theme::pal(ui).control_active;
            let bar = egui::ProgressBar::new(part).desired_width(360.0);
            ui.add(bar.desired_height(6.0));
        });
        ui.add_space(4.0);
        let grey = theme::pal(ui).text_secondary;
        ui.label(RichText::new(under).small().color(grey));
        ui.add_space(8.0);
        let (words, hover) = button;
        pressed =
            theme::dialog_buttons(ui, &[DialogButton::new(Role::Cancel, words, hover)]).is_some();
    });
    ctx.request_repaint_after(Duration::from_millis(100));
    pressed
}
