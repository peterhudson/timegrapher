//! Typed number entries: a text box you type a value into, committed with
//! Enter or by clicking away, with a short list of common values beside it.

use eframe::egui;

/// How a field shows and reads its value.
pub struct Format {
    pub show: fn(f64) -> String,
    pub parse: fn(&str) -> Option<f64>,
}

/// While a text field is in hand, the mouse's press and its release each
/// reach the window in a frame of their own, whatever came before the press
/// in an earlier one: the rest of `raw` is kept for the next frame. A tap, or
/// a click in a slow frame, brings them all at once, and what the click does
/// is done before the field it leaves is drawn to keep its text (#4477).
/// Esc keeps nothing back: what was clicked before the E-STOP is stopped with
/// it, not done after.
pub fn click_apart(ctx: &egui::Context, raw: &mut egui::RawInput) {
    use egui::Event;
    let kept = egui::Id::new("events after a press");
    let mut events = ctx
        .data_mut(|d| d.remove_temp::<Vec<Event>>(kept))
        .unwrap_or_default();
    events.append(&mut raw.events);
    raw.events = events;
    let in_hand = ctx.memory(|m| m.focused());
    let field = in_hand.and_then(|id| egui::TextEdit::load_state(ctx, id));
    if field.is_none() || crate::app::e_stop::esc_in(raw) {
        return;
    }
    let button = |e: &Event| matches!(e, Event::PointerButton { .. });
    let moved = |e: &Event| matches!(e, Event::PointerMoved(_) | Event::MouseMoved(_));
    let Some(first) = raw.events.iter().position(|e| !moved(e)) else {
        return;
    };
    // The next press or release after whatever comes first.
    let next = raw.events[first + 1..].iter().position(button);
    let Some(next) = next.map(|i| first + 1 + i) else {
        return;
    };
    let rest = raw.events.split_off(next);
    ctx.data_mut(|d| d.insert_temp(kept, rest));
    ctx.request_repaint();
}

/// Plain number with up to one decimal, and an optional unit after it.
pub fn plain(v: f64) -> String {
    timegrapher_core::figure_text::plain_text(v)
}

/// Read a number, allowing a decimal comma and a trailing unit such as
/// "ms", "s" or "°".
pub fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let s = s.trim_start_matches('±');
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(s.len());
    let v: f64 = s[..end].parse().ok()?;
    v.is_finite().then_some(v)
}

/// [`parse_number`] for a box where 0 means none: an emptied box reads
/// as 0, so Return on it clears the value just as typing 0 does (#2516).
pub fn parse_number_or_none(s: &str) -> Option<f64> {
    if s.trim().is_empty() {
        return Some(0.0);
    }
    parse_number(s)
}

/// Seconds shown as "30 s", "5 min", "2 h" or "1:30:00".
pub fn duration(v: f64) -> String {
    timegrapher_core::figure_text::duration_text(v)
}

/// From `least` to `most` seconds as [`duration`] writes each: one length
/// where they read the same, else "1 to 2 min", the unit once where both
/// share it, and "45 s to 1 min" where they don't (Hugh, #1733).
pub fn duration_range(least: f64, most: f64) -> String {
    let (a, b) = (duration(least), duration(most));
    if a == b {
        return a;
    }
    let unit = |t: &str| {
        t.rsplit_once(' ')
            .map(|(n, u)| (n.to_string(), u.to_string()))
    };
    match (unit(&a), unit(&b)) {
        (Some((n, u)), Some((_, v))) if u == v => format!("{n} to {b}"),
        _ => format!("{a} to {b}"),
    }
}

/// Read "45", "45 s", "5 min", "5m", "2 h", "1:30" or "1:02:30" as seconds.
pub fn parse_duration(s: &str) -> Option<f64> {
    let s = s.trim().to_lowercase().replace(',', ".");
    if s.contains(':') {
        let mut total = 0.0;
        for part in s.split(':') {
            // Each part a number as `parse_number` reads one: "nan" and
            // "inf" parse as f64 but are no time (#1650).
            let v: f64 = part.trim().parse().ok().filter(|v: &f64| v.is_finite())?;
            total = total * 60.0 + v;
        }
        return total.is_finite().then_some(total);
    }
    let v = parse_number(&s)?;
    let unit = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ');
    let k = match unit.trim() {
        "" | "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
        "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        _ => return None,
    };
    Some(v * k)
}

/// Read hours: a bare number is hours, "1:30" is an hour and a half, and
/// a length with its unit, "30 min", is as [`parse_duration`] reads it. An
/// "h" left at the end, as the box shows it, changes none ("24:30 h").
pub fn parse_hours(s: &str) -> Option<f64> {
    let s = s.trim_end_matches(['h', ' ']);
    let a_unit = s.chars().any(char::is_alphabetic);
    match s.matches(':').count() {
        0 if !a_unit => parse_number(s),
        // Read as minutes and seconds, so a sixtieth is hours and minutes.
        1 => Some(parse_duration(s)? / 60.0),
        _ => Some(parse_duration(s)? / 3600.0),
    }
}

/// Hours to a hundredth, so "45 min" typed shows as 0.75.
pub fn hours(v: f64) -> String {
    format!("{}", (v * 100.0).round() / 100.0)
}

/// A text box for `value`. While it has focus the typed text is kept as is;
/// Enter or clicking away reads it, clamps it to `range` and returns true if
/// the value changed (#2518). Esc is the E-STOP alone (#3285).
/// Text that doesn't read as a number is dropped.
pub fn entry(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    fmt: &Format,
    width: f32,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    entry_framed(ui, id, value, range, fmt, width, true)
}

/// [`entry`] with its widget id given, for a box a caller (or a test)
/// must find again.
pub fn entry_at(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    fmt: &Format,
    width: f32,
) -> bool {
    entry_framed(ui, id, value, range, fmt, width, true)
}

/// [`entry`], with or without its own frame.
fn entry_framed(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    fmt: &Format,
    width: f32,
    frame: bool,
) -> bool {
    let shown = (fmt.show)(*value);
    let Some(v) = typed_framed(ui, id, &shown, &shown, width, frame).and_then(|t| (fmt.parse)(&t))
    else {
        return false;
    };
    let v = v.clamp(*range.start(), *range.end());
    let changed = v != *value;
    if changed {
        *value = v;
    }
    changed
}

/// A text box showing `shown`. While it has focus the typed text is kept
/// as is; where `start` differs from `shown` (a box whose words go round
/// its value, `Auto 28800`), typing starts from `start`, all of it
/// selected, so what is typed replaces it. Return or clicking away hands
/// back the text typed, where it is neither (#2518).
fn typed_framed(
    ui: &mut egui::Ui,
    id: egui::Id,
    shown: &str,
    start: &str,
    width: f32,
    frame: bool,
) -> Option<String> {
    let buf = id.with("text");
    let kept = ui.data_mut(|d| d.get_temp::<String>(buf));
    let fresh = kept.is_none();
    let mut text = kept.unwrap_or_else(|| shown.to_string());
    // Without its own frame it sits in a field's ([`combo_frame`]), its
    // text against the ▾'s room on the right: no right margin of its own.
    let margin = if frame {
        egui::Margin::symmetric(4, 2)
    } else {
        egui::Margin {
            left: 4,
            right: 0,
            top: 2,
            bottom: 2,
        }
    };
    let resp = ui.add(
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .frame(frame)
            .margin(margin)
            .desired_width(width),
    );
    let mut typed = None;
    if resp.lost_focus() {
        if text != start && text != shown {
            typed = Some(text);
        }
        ui.data_mut(|d| d.remove::<String>(buf));
    } else if resp.has_focus() {
        // The first frame with the focus: nothing typed is kept yet.
        if fresh && start != shown {
            text = start.to_string();
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                let all = egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(text.chars().count()),
                );
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), id);
            }
        }
        ui.data_mut(|d| d.insert_temp(buf, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(buf));
    }
    typed
}

/// A drop-down of common values next to an entry. Returns true if one was
/// picked.
pub fn presets(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut f64,
    options: &[f64],
    show: fn(f64) -> String,
) -> bool {
    let mut picked = *value;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text("")
        .width(18.0)
        .show_ui(ui, |ui| {
            for &o in options {
                ui.selectable_value(&mut picked, o, show(o));
            }
        });
    if picked != *value {
        *value = picked;
        true
    } else {
        false
    }
}

/// One control `width` wide and a control's height for `value`, typed or
/// picked: `prefix` and the typed value, with a ▾ inside at the right that
/// lists `options`. Tab goes from its text to the next control's and passes
/// the ▾, as every option can be typed (#4695). Returns the control's
/// response, and true if the value changed.
#[allow(clippy::too_many_arguments)]
pub fn combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    fmt: &Format,
    options: &[f64],
    show: fn(f64) -> String,
    prefix: &str,
    width: f32,
) -> (egui::Response, bool) {
    let (rect, arrow, mut child) = combo_frame(ui, id_salt, prefix, width, egui::Sense::CLICK);
    let mut typed = *value;
    let w = child.available_width();
    let mut changed = {
        let id = child.make_persistent_id(id_salt);
        entry_framed(&mut child, id, &mut typed, range, fmt, w, false)
    };
    let mut picked = None;
    egui::Popup::menu(&arrow)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            for &o in options {
                if ui.selectable_label(o == *value, show(o)).clicked() {
                    picked = Some(o);
                }
            }
        });
    if let Some(o) = picked {
        typed = o;
        changed = true;
    }
    let changed = changed && typed != *value;
    if changed {
        *value = typed;
    }
    (combo_hover(ui, id_salt, rect, arrow), changed)
}

/// What a typed-or-picked field adds to the width of its words: the room
/// left of them and its ▾ ([`combo_frame`]), and the text box's left
/// margin ([`typed_framed`]).
pub const COMBO_CHROME_W: f32 = 10.0 + ARROW_W + 4.0;

/// The ▾'s part of a typed-or-picked field, at its right.
const ARROW_W: f32 = 24.0;

/// The frame of a field typed or picked, `width` wide and a control's
/// height, with a ▾ inside at the right: its rect, the ▾'s response, and
/// a row left of the ▾ for the text, `prefix` already in it. Tab stops at
/// the ▾ where `arrow_sense` is focusable: a beat rate's Auto can't be typed.
fn combo_frame(
    ui: &mut egui::Ui,
    id_salt: &str,
    prefix: &str,
    width: f32,
    arrow_sense: egui::Sense,
) -> (egui::Rect, egui::Response, egui::Ui) {
    let pal = crate::theme::pal(ui);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, crate::theme::CONTROL_H),
        egui::Sense::hover(),
    );
    let arrow = egui::Rect::from_min_max(egui::pos2(rect.right() - ARROW_W, rect.top()), rect.max);
    let arrow_resp = ui.interact(
        arrow,
        ui.make_persistent_id((id_salt, "options")),
        arrow_sense,
    );
    let fill = if arrow_resp.hovered() {
        pal.control_hover
    } else {
        pal.control
    };
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(crate::theme::CONTROL_RADIUS),
        fill,
    );
    // The ▾, 10 in from the right edge, drawn as a pop-up's is: the field
    // reads as live as the pop-ups beside it.
    let c = egui::pos2(rect.right() - 14.0, rect.center().y);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            c + egui::vec2(-5.0, -3.0),
            c + egui::vec2(5.0, -3.0),
            c + egui::vec2(0.0, 3.5),
        ],
        pal.text,
        egui::Stroke::NONE,
    ));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                rect.min + egui::vec2(10.0, 0.0),
                egui::pos2(arrow.left(), rect.bottom()),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 4.0;
    if !prefix.is_empty() {
        child.label(egui::RichText::new(prefix).color(pal.text_secondary));
    }
    (rect, arrow_resp, child)
}

/// The hover of a typed-or-picked field: the whole field, the typed text
/// included, as the space it took lies under the text box and its ▾.
fn combo_hover(
    ui: &mut egui::Ui,
    id_salt: &str,
    rect: egui::Rect,
    arrow: egui::Response,
) -> egui::Response {
    let whole = ui.interact(
        rect,
        ui.make_persistent_id((id_salt, "hover")),
        egui::Sense::hover(),
    );
    whole.union(arrow)
}

/// The beat rate as a field like Lift (Hugh 124 on #2224): `shown` in the
/// box (`18000 bph`, `Auto 28800`, `Auto 17571 heard`), a rate typed or
/// picked from the ▾ (Auto, then the standard rates, the one set ticked:
/// a typed rate off them ticks nothing). Typing starts from the rate set.
/// Text typed is read by core's `input_domain::bph_text`, refused, never
/// clamped. Returns the field's response, and where something was typed
/// or picked, the rate (None for Auto), or the words that refuse it.
pub fn bph_field(
    ui: &mut egui::Ui,
    id_salt: &str,
    bph: Option<u32>,
    shown: &str,
    width: f32,
) -> (egui::Response, Option<Result<Option<u32>, String>>) {
    rate_field(ui, id_salt, bph, shown, width, |ui, b| {
        bph_choices(ui, b, false)
    })
}

/// [`bph_field`], its ▾ filled by `choices`: [`bph_given_choices`] where
/// a beat rate has to be given.
pub fn rate_field(
    ui: &mut egui::Ui,
    id_salt: &str,
    bph: Option<u32>,
    shown: &str,
    width: f32,
    choices: impl FnOnce(&mut egui::Ui, &mut Option<u32>),
) -> (egui::Response, Option<Result<Option<u32>, String>>) {
    let (rect, arrow, mut child) = combo_frame(ui, id_salt, "", width, egui::Sense::click());
    let start = bph.map(|b| b.to_string()).unwrap_or_default();
    let w = child.available_width();
    let typed = typed_framed(&mut child, bph_field_id(id_salt), shown, &start, w, false);
    let mut picked = bph;
    egui::Popup::menu(&arrow)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| choices(ui, &mut picked));
    let set = match typed {
        Some(t) => Some(
            timegrapher_core::input_domain::bph_text(t.trim())
                .map(Some)
                .map_err(|_| timegrapher_core::input_domain::bph_refused_text()),
        ),
        None => (picked != bph).then_some(Ok(picked)),
    };
    (combo_hover(ui, id_salt, rect, arrow), set)
}

/// The standard beat rates, with no Auto, the one in use ticked.
pub fn bph_given_choices(ui: &mut egui::Ui, bph: &mut Option<u32>) {
    for v in timegrapher_core::beats::STANDARD_BPH {
        if crate::theme::menu_item(ui, *bph == Some(v), format!("{v} bph")).clicked() {
            *bph = Some(v);
        }
    }
}

/// The text box of the [`bph_field`] named `id_salt`: one on screen at a
/// time, so its id is its name's, wherever it is drawn.
pub fn bph_field_id(id_salt: &str) -> egui::Id {
    egui::Id::new(("bph field", id_salt))
}

/// The rate in the text being typed in the [`bph_field`] named `id_salt`,
/// None where it reads as none; None while nothing is typed there.
pub fn bph_typing(ctx: &egui::Context, id_salt: &str) -> Option<Option<u32>> {
    let text = ctx.data(|d| d.get_temp::<String>(bph_field_id(id_salt).with("text")))?;
    Some(timegrapher_core::input_domain::bph_text(text.trim()).ok())
}

/// The beat rate's choices: Auto, then the standard rates, the one in use
/// ticked. With `typed_first`, a rate set off them heads the list, ticked,
/// where the menu stands in for the field (Hugh 124 on #2224).
pub fn bph_choices(ui: &mut egui::Ui, bph: &mut Option<u32>, typed_first: bool) {
    use timegrapher_core::beats::STANDARD_BPH;
    let typed = bph
        .filter(|b| typed_first && !STANDARD_BPH.contains(b))
        .map(|b| (Some(b), format!("{b} bph")));
    let choices = typed
        .into_iter()
        .chain(std::iter::once((
            None,
            "Auto: found from the beats".to_string(),
        )))
        .chain(
            STANDARD_BPH
                .into_iter()
                .map(|b| (Some(b), format!("{b} bph"))),
        );
    for (v, words) in choices {
        if crate::theme::menu_item(ui, *bph == v, words).clicked() {
            *bph = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: egui::Key) -> Vec<egui::Event> {
        [true, false]
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .into()
    }

    /// Return in a typed number box commits what was typed (#2518). (Esc
    /// is the E-STOP alone, #3285: it never reaches a box.)
    #[test]
    fn return_keeps_a_typed_number() {
        const F: Format = Format {
            show: plain,
            parse: parse_number_or_none,
        };
        let ctx = egui::Context::default();
        let id = egui::Id::new("escape box");
        let mut value = 28800.0;
        let frame = |value: &mut f64, events: Vec<egui::Event>| {
            let mut changed = false;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        changed = entry_at(ui, id, value, 0.0..=72000.0, &F, 70.0);
                    });
                },
            );
            changed
        };
        let select_all = || {
            let mut e = key(egui::Key::A);
            for k in &mut e {
                if let egui::Event::Key { modifiers, .. } = k {
                    *modifiers = egui::Modifiers::COMMAND;
                }
            }
            e
        };
        frame(&mut value, vec![]);
        ctx.memory_mut(|m| m.request_focus(id));
        frame(&mut value, vec![]);
        frame(&mut value, select_all());
        frame(&mut value, vec![egui::Event::Text("21600".into())]);
        assert!(frame(&mut value, key(egui::Key::Enter)));
        assert_eq!(value, 21600.0);
    }

    #[test]
    fn reads_numbers_and_durations() {
        assert_eq!(parse_number("52"), Some(52.0));
        assert_eq!(parse_number(" 52,5° "), Some(52.5));
        assert_eq!(parse_number("±10 ms"), Some(10.0));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_duration("45"), Some(45.0));
        assert_eq!(parse_duration("5 min"), Some(300.0));
        assert_eq!(parse_duration("5m"), Some(300.0));
        assert_eq!(parse_duration("2h"), Some(7200.0));
        assert_eq!(parse_duration("1:30"), Some(90.0));
        assert_eq!(parse_duration("1:02:30"), Some(3750.0));
        assert_eq!(parse_duration("5 fortnights"), None);
        for bad in ["nan:00", "1:inf", "inf:30", "1e308:0:0"] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
        assert_eq!(duration(30.0), "30 s");
        assert_eq!(duration(300.0), "5 min");
        assert_eq!(duration(60.0), "1 min");
        assert_eq!(duration(90.0), "90 s");
        assert_eq!(duration(7200.0), "2 h");
        assert_eq!(duration(3750.0), "1:02:30");
        assert_eq!(duration_range(62.0, 62.0), "62 s");
        assert_eq!(duration_range(60.0, 120.0), "1 to 2 min");
        assert_eq!(duration_range(45.0, 60.0), "45 s to 1 min");
        assert_eq!(plain(62.5), "62.5");
        assert_eq!(plain(10.0), "10");
    }

    /// A Cycle's hours: what is typed is what is read (#3462).
    #[test]
    fn reads_hours() {
        for (typed, h) in [
            ("24", 24.0),
            ("1,5", 1.5),
            ("30 min", 0.5),
            ("3 h", 3.0),
            ("1:30", 1.5),
            ("1:30:00", 1.5),
            ("24 h", 24.0),
            ("24:30 h", 24.5),
        ] {
            assert_eq!(parse_hours(typed), Some(h), "{typed}");
        }
        assert_eq!(parse_hours("5 fortnights"), None);
        assert_eq!((hours(24.0), hours(0.75)), ("24".into(), "0.75".into()));
    }

    /// The beat rate field typed into, `typed` then Return, from `bph`
    /// set: what it hands back, and the text it shows after.
    fn bph_typed(bph: Option<u32>, typed: &str) -> (Option<Result<Option<u32>, String>>, String) {
        let ctx = egui::Context::default();
        let id = bph_field_id("test bph");
        let shown = bph.map_or("Auto 28800".to_string(), |b| format!("{b} bph"));
        let mut set = None;
        let mut frame = |events: Vec<egui::Event>| {
            let out = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        if let Some(s) = bph_field(ui, "test bph", bph, &shown, 160.0).1 {
                            set = Some(s);
                        }
                    });
                },
            );
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        frame(vec![]);
        ctx.memory_mut(|m| m.request_focus(id));
        frame(vec![]);
        let started = frame(vec![]);
        // Typing starts from the rate set, all of it selected.
        let start = bph.map(|b| b.to_string()).unwrap_or_default();
        assert!(started.contains(&start) || start.is_empty(), "{started:?}");
        let mut events = vec![egui::Event::Text(typed.to_string())];
        events.extend(key(egui::Key::Enter));
        frame(events);
        let after = frame(vec![]);
        (set, after.join("|"))
    }

    /// A beat rate typed is read by core's `bph_text`: refused, never
    /// clamped, out of range or not whole, with core's words capitalised;
    /// the box puts back the rate it had (Hugh 124 on #2224).
    #[test]
    fn a_typed_beat_rate_is_refused_not_clamped() {
        let refused = "Beat rate: a whole number, 12000 to 72000 bph";
        assert_eq!(timegrapher_core::input_domain::bph_refused_text(), refused);
        for typed in ["11999", "72001", "17570.5", "abc"] {
            let (set, after) = bph_typed(Some(18_000), typed);
            assert_eq!(set, Some(Err(refused.to_string())), "{typed}");
            assert!(after.contains("18000 bph"), "{typed}: {after}");
        }
        for (typed, set) in [("17570", 17_570), ("12000", 12_000), ("72000", 72_000)] {
            assert_eq!(
                bph_typed(Some(18_000), typed).0,
                Some(Ok(Some(set))),
                "{typed}"
            );
        }
        // On Auto too, and a standard rate typed is that rate.
        assert_eq!(bph_typed(None, "28800").0, Some(Ok(Some(28_800))));
        // Nothing typed, nothing set.
        assert_eq!(bph_typed(Some(18_000), "18000").0, None);
    }

    /// The ▾ ticks the standard rate set, and nothing for a rate typed
    /// off them; where the menu stands in for the field, a typed rate
    /// heads it, ticked (Hugh 124 on #2224).
    #[test]
    fn the_rate_menu_ticks_only_a_rate_it_lists() {
        let items = |bph: Option<u32>, typed_first: bool| {
            let ctx = egui::Context::default();
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut b = bph;
                    bph_choices(ui, &mut b, typed_first);
                });
            });
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let ticked = |v: &[String]| {
            v.iter()
                .filter(|t| t.starts_with('✓'))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(ticked(&items(Some(17_570), false)), Vec::<String>::new());
        assert!(!items(Some(17_570), false)
            .iter()
            .any(|t| t.contains("17570")));
        assert_eq!(ticked(&items(Some(18_000), false)), ["✓ 18000 bph"]);
        assert_eq!(
            ticked(&items(None, false)),
            ["✓ Auto: found from the beats"]
        );
        let first = items(Some(17_570), true);
        assert_eq!(first[0], "✓ 17570 bph", "{first:?}");
        assert_eq!(ticked(&first).len(), 1);
        assert_eq!(items(Some(18_000), true)[0], "Auto: found from the beats");
    }
}
