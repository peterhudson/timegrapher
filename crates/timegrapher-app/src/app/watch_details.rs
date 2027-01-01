//! A watch's details as boxes typed into where they stand, and the list
//! of the fields every watch has, in Settings › General (#4833).

use super::*;
use library::{Library, Watch, WatchEntry};
use watches_view::Side;

/// The width a label has beside its box, pt; a longer one is cut.
const LABEL_W: f32 = 120.0;

/// Words typed in one of a watch's boxes and not yet in its file.
#[derive(Debug, Clone)]
pub(super) struct Typed {
    /// The box they are in.
    id: egui::Id,
    /// The watch, by its id.
    watch: String,
    /// The field's name, or none: the watch's notes.
    field: Option<String>,
    /// What the watch had there.
    was: String,
    text: String,
    /// They couldn't be written: tried again once the box is typed in or
    /// picked again, other words are written, or the app ends.
    failed: bool,
}

impl Typed {
    /// Put the words where they belong in `w`.
    fn put(&self, w: &mut Watch) -> Result<(), String> {
        match &self.field {
            Some(name) => w.fill_field(name, &self.was, &self.text),
            None => {
                w.notes = (!self.text.trim().is_empty()).then(|| self.text.clone());
                Ok(())
            }
        }
    }
}

/// The boxes of `w` for the fields `listed`: each one's name and what it
/// holds. A field an earlier version gave the watch twice has a box for
/// each value, and a value with no label one after the rest.
fn boxes(listed: &[String], w: &Watch) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for name in listed {
        let mut values: Vec<&str> = w.field_values(name).collect();
        if values.is_empty() {
            values.push("");
        }
        all.extend(values.iter().map(|v| (name.clone(), v.to_string())));
    }
    all.extend(w.field_values("").map(|v| (String::new(), v.to_string())));
    all
}

/// Accent words with no frame, clicked: an inline action.
fn inline_action(ui: &mut egui::Ui, words: &str) -> egui::Response {
    let accent = theme::pal(ui).accent;
    ui.spacing_mut().button_padding.x = 0.0;
    ui.add(egui::Button::new(RichText::new(words).color(accent)).frame(false))
}

impl TimegrapherApp {
    /// Why the watches can't be changed here, if they can't.
    pub(super) fn watches_locked(&self) -> Option<&'static str> {
        let writable = matches!(&self.library, Ok(Some(l)) if l.read_only.is_none());
        (!writable).then_some("This copy of the app can only read your watches")
    }

    /// The watch's header, and Edit Watch opened from it.
    pub(super) fn watch_header(&mut self, ui: &mut egui::Ui, e: &WatchEntry) {
        let locked = self.watches_locked();
        if watches::header(ui, e, &self.cal, &mut self.watches_view.thumbs, locked) {
            self.watches_view.watch_form = Some(watches::Form {
                watch: e.watch.clone(),
                new: false,
                error: None,
            });
        }
    }

    /// The columns of the page of `e` that don't stand beside its takes,
    /// and its takes, as a choice: the one to show here. A page opens on its
    /// takes.
    pub(super) fn side_choice(&mut self, ui: &mut egui::Ui, e: &WatchEntry) -> Side {
        let v = &mut self.watches_view;
        let takes = format!("Takes {}", e.takes.len());
        let mut choices = vec![(Side::Takes, takes.as_str(), "The takes, newest first")];
        if !v.details_beside && !e.watch.id.is_empty() {
            let hint = "This watch's fields, notes and photos";
            choices.insert(0, (Side::Details, "Details", hint));
        }
        if !v.note_beside {
            choices.push((Side::Note, "Note", "The picked take's note and photos"));
        }
        let picked = v.side.as_ref().map(|(_, side)| *side);
        let here = picked.filter(|p| choices.iter().any(|(side, ..)| side == p));
        let mut side = here.unwrap_or(Side::Takes);
        if choices.len() > 1 {
            let was = side;
            ui.horizontal(|ui| theme::segmented(ui, &mut side, &choices));
            if side != was {
                v.side = Some((v.shown(), side));
            }
        }
        side
    }

    /// The watch's fields, notes and photos.
    pub(super) fn watch_details(&mut self, ui: &mut egui::Ui, e: &WatchEntry) {
        let locked = self.watches_locked();
        let listed = match &self.library {
            Ok(Some(l)) => l.fields().to_vec(),
            _ => Vec::new(),
        };
        let mut edit_fields = false;
        watches::panel(ui, |ui| {
            let all = boxes(&listed, &e.watch);
            for (i, (name, was)) in all.iter().enumerate() {
                let nth = all[..i].iter().filter(|(n, _)| n == name).count();
                self.field_row(ui, &e.watch, (name, nth), was, locked);
            }
            edit_fields = inline_action(ui, "Edit Fields…")
                .on_hover_text("Choose the fields every watch has, in Settings > General")
                .clicked();
            let label = ui.label("Notes on This Watch");
            let was = e.watch.notes.clone().unwrap_or_default();
            self.detail_box(ui, &e.watch, None, &was, locked)
                .labelled_by(label.id);
        });
        if edit_fields {
            self.open_settings(Tab::General);
            self.watches_view.fields_asked = true;
        }
        let mut add = false;
        watches::title_row(ui, "Photos", None, |ui| {
            add = ui
                .add_enabled(locked.is_none(), theme::secondary(ui, "Add Photos…"))
                .on_hover_text(
                    "Copy photos of this watch into its folder (JPEG, PNG, HEIC from an \
                     iPhone, or TIFF). The first by name leads its row in the list.",
                )
                .on_disabled_hover_text(locked.unwrap_or_default())
                .clicked();
        });
        if add {
            self.add_photos();
        }
        if e.photos.is_empty() {
            watches::panel(ui, |ui| {
                ui.label(
                    RichText::new(
                        "None yet. Add Photos… puts them here, as a strip of thumbnails.",
                    )
                    .small()
                    .color(theme::pal(ui).text_secondary),
                );
            });
        } else {
            self.watch_photos(ui, e);
        }
    }

    /// The row of the `nth` box of the field `name`: its label, then its box.
    fn field_row(
        &mut self,
        ui: &mut egui::Ui,
        w: &Watch,
        (name, nth): (&str, usize),
        was: &str,
        locked: Option<&str>,
    ) {
        let shown = watches::field_name(name);
        ui.horizontal(|ui| {
            let size = Vec2::new(LABEL_W, theme::CONTROL_H);
            let label = ui
                .allocate_ui_with_layout(
                    size,
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(size);
                        ui.add(egui::Label::new(shown).truncate())
                    },
                )
                .inner;
            self.detail_box(ui, w, Some((name, nth)), was, locked)
                .labelled_by(label.id);
        });
    }

    /// The box of the field `field` of `w`, or of its notes, which has
    /// `was` in the watch's file: what is typed is held until the box is
    /// left ([`Self::keep_details`]).
    fn detail_box(
        &mut self,
        ui: &mut egui::Ui,
        w: &Watch,
        field: Option<(&str, usize)>,
        was: &str,
        locked: Option<&str>,
    ) -> egui::Response {
        // The same box wherever it is drawn, and whatever is above it.
        let id = egui::Id::new(("watch detail", &w.id, field));
        let typed = &mut self.watches_view.typed;
        let held = typed.iter().position(|t| t.id == id);
        let mut text = held.map_or(was, |i| typed[i].text.as_str()).to_string();
        let edit = match field {
            Some(_) => egui::TextEdit::singleline(&mut text),
            None => egui::TextEdit::multiline(&mut text).desired_rows(3),
        };
        let edit = (edit.id(id).desired_width(f32::INFINITY)).margin(egui::Margin::symmetric(8, 5));
        let r = ui
            .add_enabled(locked.is_none(), edit)
            .on_disabled_hover_text(locked.unwrap_or_default());
        if r.changed() && held.is_none() {
            typed.push(Typed {
                id,
                watch: w.id.clone(),
                field: field.map(|(name, _)| name.to_string()),
                was: was.to_string(),
                text: text.clone(),
                failed: false,
            });
        }
        if let Some(t) = typed.iter_mut().find(|t| t.id == id) {
            t.failed &= !(r.changed() || r.gained_focus());
            t.text = text;
        }
        r
    }

    /// Write what was typed in a watch's boxes into its file, once its box
    /// is left, in whatever way: `on` has the keyboard now. Words that
    /// can't be written stay in their box, and the status bar says why;
    /// once other words are written they are tried again.
    /// Called once a frame, after the window is drawn.
    pub(super) fn keep_details(&mut self, on: Option<egui::Id>) {
        let mut wrote = false;
        for mut t in std::mem::take(&mut self.watches_view.typed) {
            let in_hand = on == Some(t.id);
            if !in_hand && !t.failed && t.text != t.was {
                match self.write_detail(&t) {
                    Ok(()) => wrote = true,
                    Err(e) => {
                        self.error(format!("Couldn't save the watch's details: {e}"));
                        t.failed = true;
                    }
                }
            }
            if in_hand || t.failed {
                self.watches_view.typed.push(t);
            }
        }
        if wrote {
            self.retry_details();
        }
    }

    /// Every box's words are written as the app ends, those that couldn't
    /// be before tried once more.
    pub(super) fn keep_details_at_exit(&mut self) {
        self.retry_details();
        self.keep_details(None);
    }

    /// Words that couldn't be written are tried at the next
    /// [`Self::keep_details`].
    fn retry_details(&mut self) {
        for t in &mut self.watches_view.typed {
            t.failed = false;
        }
    }

    fn write_detail(&mut self, t: &Typed) -> Result<(), String> {
        let Ok(Some(lib)) = &mut self.library else {
            return Err("There is no Watches folder".into());
        };
        let e = lib.watches.iter().find(|e| e.watch.id == t.watch);
        let e = e.ok_or("it is no longer in your watches")?;
        let mut w = e.watch.clone();
        t.put(&mut w)?;
        lib.update(&w)
    }

    /// Settings › General's list of the fields every watch has.
    pub(super) fn fields_group(&mut self, ui: &mut egui::Ui) {
        let locked = self.watches_locked();
        let Ok(Some(lib)) = &self.library else {
            return;
        };
        let top = ui.cursor().min;
        let mut own = self.watches_view.own_field.take();
        let before = own.clone();
        let refused = self.watches_view.fields_refused.take();
        let act = theme::wide_group(ui, "Fields on Every Watch", None, |g| {
            g.whole(|ui| {
                ui.label(
                    RichText::new(
                        "Every watch has these boxes. What you filled in for a field you remove \
                         is kept, and comes back if you add it again.",
                    )
                    .size(theme::CAPTION_PT)
                    .color(theme::pal(ui).text_secondary),
                );
                ui.add_space(4.0);
                let act = ui
                    .add_enabled_ui(locked.is_none(), |ui| field_chips(ui, lib, &mut own))
                    .inner;
                if let Some(why) = &refused {
                    ui.add_space(4.0);
                    theme::alert_label(ui, theme::Alert::Bad, why, false);
                }
                act
            })
        });
        if std::mem::take(&mut self.watches_view.fields_asked) {
            let title = egui::Rect::from_min_size(top, Vec2::new(1.0, theme::CONTROL_H));
            ui.scroll_to_rect(title, Some(egui::Align::TOP));
        }
        // It goes once the name is typed in, or another change is made.
        self.watches_view.fields_refused = refused.filter(|_| own == before && act.is_none());
        self.watches_view.own_field = own;
        let Ok(Some(lib)) = &mut self.library else {
            return;
        };
        let done = match &act {
            Some(FieldAct::Add(name)) => lib.add_field(name),
            Some(FieldAct::Remove(name)) => lib.remove_field(name),
            None => return,
        };
        match done {
            Ok(()) => self.watches_view.own_field = None,
            Err(e) => self.watches_view.fields_refused = Some(e),
        }
    }
}

/// What was asked of the list of fields.
enum FieldAct {
    Add(String),
    Remove(String),
}

/// The fields as chips, each with its ×, then Add Field; `own` is the name
/// being typed for one of the user's own.
fn field_chips(ui: &mut egui::Ui, lib: &Library, own: &mut Option<String>) -> Option<FieldAct> {
    let mut act = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for name in lib.fields() {
            if chip(ui, name) {
                act = Some(FieldAct::Remove(name.clone()));
            }
        }
        if let Some(name) = own {
            let r = ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text("The field's name")
                    .desired_width(160.0)
                    .margin(egui::Margin::symmetric(8, 5)),
            );
            if r.lost_focus() {
                if name.trim().is_empty() {
                    *own = None;
                } else {
                    act = Some(FieldAct::Add(name.clone()));
                }
            } else if name.is_empty() && !r.has_focus() {
                r.request_focus();
            }
            return;
        }
        ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        let words = RichText::new("Add Field ⏷").color(theme::pal(ui).accent);
        ui.menu_button(words, |ui| {
            for name in lib.fields_to_suggest() {
                if ui.button(name).clicked() {
                    act = Some(FieldAct::Add(name.into()));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Your Own…").clicked() {
                *own = Some(String::new());
                ui.close();
            }
        })
        .response
        .on_hover_text("Give every watch another field: a suggested one, or one of your own");
    });
    act
}

/// A field's chip: its name, cut where it is wider than the row, and a ×.
/// Whether the × was pressed.
fn chip(ui: &mut egui::Ui, name: &str) -> bool {
    let (pal, font) = (theme::pal(ui), egui::FontId::proportional(13.0));
    let (pad, cross) = (10.0, 24.0);
    let shown = theme::middle_cut(ui, name, &font, ui.max_rect().width() - pad - cross);
    let words = ui.fonts_mut(|f| f.layout_no_wrap(shown, font, pal.text));
    let size = Vec2::new(pad + words.size().x + cross, theme::CONTROL_H);
    let (rect, whole) = ui.allocate_exact_size(size, egui::Sense::hover());
    let radius = egui::CornerRadius::same(theme::CONTROL_RADIUS);
    ui.painter().rect_filled(rect, radius, pal.control);
    let at = egui::pos2(rect.left() + pad, rect.center().y - words.size().y / 2.0);
    ui.painter().galley(at, words, pal.text);
    whole.on_hover_text(name);
    let right = egui::Rect::from_min_max(egui::pos2(rect.right() - cross, rect.top()), rect.max);
    let words = format!("Remove {name}");
    let r = ui
        .interact(
            right,
            ui.id().with(("remove field", name)),
            egui::Sense::click(),
        )
        .on_hover_text(format!(
            "Take {name} off every watch. What is filled in is kept."
        ));
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), words.clone())
    });
    let ink = if r.hovered() {
        pal.text
    } else {
        pal.text_secondary
    };
    ui.painter().text(
        right.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(14.0),
        ink,
    );
    r.clicked()
}
