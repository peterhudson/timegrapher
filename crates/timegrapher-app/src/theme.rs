//! The look of the app: colours for the light and dark themes, the type
//! scale, spacing, and a few widgets that egui doesn't have (cards, section
//! headers, a segmented control, switches and chips).
//!
//! Colour carries meaning and nothing else: each reading has its colour
//! everywhere (rate magenta, amplitude violet, beat error amber, Tick blue,
//! Tock deep orange) and the position is teal. Red is a failure's icon,
//! green the Listening dot, and one accent marks what can be pressed or is
//! selected. The rest is greys: a warning is a triangle in the text colour.

use eframe::egui::{
    self, Align, AtomExt as _, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Layout, Margin, Response, RichText, Sense, Shadow, Stroke, TextStyle, Theme, Ui,
    Vec2,
};
use std::sync::Arc;
use timegrapher_core::palette as core_palette;

/// The colours of one theme, from [`timegrapher_core::palette`].
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Behind everything: the window, the menu bar, the gaps between cards.
    pub window: Color32,
    /// Cards: the readings, the panes, the groups of settings.
    pub card: Color32,
    /// Buttons, fields and the track of a segmented control.
    pub control: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    /// The selected segment of a segmented control.
    pub raised: Color32,
    /// Hairlines between areas.
    pub separator: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub accent: Color32,
    /// Text on the accent colour (and on Bad's red icon).
    pub on_accent: Color32,
    pub tick: Color32,
    pub tock: Color32,
    /// The watch's position: the track, the brush and the Positions Test.
    pub positions: Color32,
    /// Each position's colour where several share a plot (core's
    /// `Palette::position_series`).
    pub position_series: [Color32; 8],
    /// A failure's icon, never text.
    pub bad: Color32,
    /// The dot beside "Listening to …".
    pub live: Color32,
    /// The marks on the tick tock profile: greys, told apart by line style.
    pub unlock: Color32,
    pub drop: Color32,
    pub peak: Color32,
    /// The three sounds on the tick tock profile.
    pub sound: Color32,
    /// The lines on a plot by strength: see [`crate::strength`].
    pub grid_opacity: f32,
    pub axis_opacity: f32,
    pub callout: Color32,
    /// Amplitude, rate and beat error wherever they are drawn: over the
    /// strip, on their charts, in their distributions and in Steadiness.
    /// Each colour means one thing across the app, so nothing else on a
    /// plot is coloured.
    pub trace_amplitude: Color32,
    pub trace_rate: Color32,
    pub trace_beat_error: Color32,
    /// How strongly the paper strip's track shows the position, as
    /// fractions of [`Palette::positions`]: `track[0]` through the settling
    /// after each change, then fading over [`TRACK_FADE_S`] from
    /// `track[1]` to `track[2]`, where it stays. Stronger in light mode,
    /// where teal on white is fainter.
    pub track: [f32; 3],
}

pub const TRACK_FADE_S: f64 = 40.0;
/// The plot behind the beats takes the track at this much of its strength.
pub const TRACK_WASH: f32 = 1.0 / 6.0;
/// Words and codes drawn on solid teal (the brush's swatch, a lit
/// position button): dark in both themes.
pub const ON_TEAL: Color32 = Color32::from_rgb(0x1d, 0x1d, 0x1f);
/// What a sheet (Settings, a question) dims the window behind it with
/// (core's [`core_palette::SHEET_BACKDROP_ALPHA`], Hugh on #2045).
pub const SHEET_BACKDROP: Color32 = Color32::from_black_alpha(core_palette::SHEET_BACKDROP_ALPHA);

/// The room between a sheet that fills the window (Set Up, Settings)
/// and the window's edges, for a window `w` points wide (Hugh 189 on
/// #3219): 32 pt from [`SHEET_WIDE`], 14 pt from [`SHEET_NARROW`], else
/// 10 pt. One rule, so the two never differ (Hugh 197 on #3240).
pub fn inset(w: f32) -> f32 {
    match w {
        w if w >= SHEET_WIDE => 32.0,
        w if w >= SHEET_NARROW => 14.0,
        _ => 10.0,
    }
}

/// Below this window width a full-window sheet's header folds: Set Up's
/// step bar says "Step 2 of 3", Settings leaves its title out.
pub const SHEET_NARROW: f32 = 900.0;

/// From this window width up, a full-window sheet keeps its widest
/// margin.
pub const SHEET_WIDE: f32 = 1400.0;

/// The width of Delete Plan…'s and Delete Calibre…'s question, points.
pub const DELETE_W: f32 = 360.0;

/// A sheet with id `id`, over [`SHEET_BACKDROP`].
pub fn sheet(id: egui::Id) -> Sheet {
    Sheet(egui::Modal::new(id).backdrop_color(SHEET_BACKDROP))
}

/// A modal that stays above the sheets opened before it
/// ([`popups_above_dialogs`]).
pub struct Sheet(egui::Modal);

impl Sheet {
    pub fn frame(self, frame: egui::Frame) -> Self {
        Self(self.0.frame(frame))
    }

    pub fn area(self, area: egui::Area) -> Self {
        Self(self.0.area(area))
    }

    pub fn backdrop_color(self, c: Color32) -> Self {
        Self(self.0.backdrop_color(c))
    }

    pub fn show<T>(
        self,
        ctx: &egui::Context,
        content: impl FnOnce(&mut Ui) -> T,
    ) -> egui::ModalResponse<T> {
        let modal = self.0.show(ctx, content);
        let (layer, pass) = (modal.response.layer_id, ctx.cumulative_pass_nr());
        ctx.data_mut(|d| {
            let open: &mut Vec<(egui::LayerId, u64)> =
                d.get_temp_mut_or_default(egui::Id::new(SHEETS_OPEN));
            open.retain(|(_, last)| last + 1 >= pass);
            match open.iter_mut().find(|(l, _)| *l == layer) {
                Some((_, last)) => *last = pass,
                None => open.push((layer, pass)),
            }
        });
        modal
    }
}

/// Where the sheets open are kept, each with the pass it last showed in,
/// in the order they opened.
const SHEETS_OPEN: &str = "sheets open";

/// Whether a key pressed is for `layer`: as with a click, not while a
/// sheet is open over it (#4230).
pub fn takes_keys(ctx: &egui::Context, layer: egui::LayerId) -> bool {
    ctx.memory(|m| m.allows_interaction(layer))
}

/// A masked stretch is hatched in the faint text colour: on the track at
/// full strength, down the plot at [`MASK_WASH`] of it.
pub const MASK_WASH: f32 = 0.35;

const fn c(x: core_palette::Rgb) -> Color32 {
    Color32::from_rgb(x.r, x.g, x.b)
}

/// How much darker [`Palette::axis_ink`] writes a faint colour.
const DARKER: f32 = 0.7;

impl Palette {
    /// The colour to write an overlay axis's words in, for a reading drawn
    /// in `c`: `c` itself, or where it is too faint for small text (as
    /// [`Palette::ink`] judges) a darker shade of it, never the text grey,
    /// so the axis still plainly belongs to its trace.
    pub fn axis_ink(&self, c: Color32) -> Color32 {
        if self.ink(c) == c {
            return c;
        }
        let dark = |v: u8| (f32::from(v) * DARKER).round() as u8;
        Color32::from_rgb(dark(c.r()), dark(c.g()), dark(c.b()))
    }

    /// The colour to write words in for something drawn in `c`: `c`
    /// itself, except where it is too faint for small text (beat error's
    /// amber and the position's teal in light mode), which take the text
    /// colour beside a mark in their own.
    pub fn ink(&self, c: Color32) -> Color32 {
        let faint = self.text == LIGHT.text && (c == self.trace_beat_error || c == self.positions);
        if faint {
            self.text
        } else {
            c
        }
    }
}

/// The core palette (shared with the MCP server's charts) in egui's colours.
const fn from_core(p: &core_palette::Palette, track: [f32; 3]) -> Palette {
    Palette {
        window: c(p.window),
        card: c(p.card),
        control: c(p.control),
        control_hover: c(p.control_hover),
        control_active: c(p.control_active),
        raised: c(p.raised),
        separator: c(p.separator),
        text: c(p.text),
        text_secondary: c(p.text_secondary),
        text_tertiary: c(p.text_tertiary),
        accent: c(p.accent),
        on_accent: c(p.on_accent),
        tick: c(p.tick),
        tock: c(p.tock),
        positions: c(p.positions),
        position_series: [
            c(p.position_series[0]),
            c(p.position_series[1]),
            c(p.position_series[2]),
            c(p.position_series[3]),
            c(p.position_series[4]),
            c(p.position_series[5]),
            c(p.position_series[6]),
            c(p.position_series[7]),
        ],
        bad: c(p.bad),
        live: c(p.live),
        unlock: c(p.callout),
        drop: c(p.callout),
        peak: c(p.callout),
        sound: c(p.callout),
        grid_opacity: p.grid_opacity,
        axis_opacity: p.axis_opacity,
        callout: c(p.callout),
        trace_amplitude: c(p.trace_amplitude),
        trace_rate: c(p.trace_rate),
        trace_beat_error: c(p.trace_beat_error),
        track,
    }
}

pub const DARK: Palette = from_core(&core_palette::DARK, [0.62, 0.48, 0.24]);
pub const LIGHT: Palette = from_core(&core_palette::LIGHT, [0.80, 0.62, 0.36]);

/// The `i`th position's colour in the theme on show's
/// [`Palette::position_series`].
pub fn position_series(ui: &Ui, i: usize) -> Color32 {
    let set = &pal(ui).position_series;
    set[i % set.len()]
}

/// What shows where no panel paints (the seams between panels): the
/// window colour, not eframe's near-black.
pub fn behind_panels(visuals: &egui::Visuals) -> [f32; 4] {
    palette(visuals.dark_mode).window.to_normalized_gamma_f32()
}

pub fn palette(dark: bool) -> &'static Palette {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

/// The palette of the theme `ui` is drawn in.
pub fn pal(ui: &Ui) -> &'static Palette {
    palette(ui.visuals().dark_mode)
}

/// The Dynamic Poise dial's case (#1762), face and outline, in the theme
/// `ui` is drawn in: core's steps over the window, the colour behind the
/// dial (Hugh on #1772).
pub fn case_colours(ui: &Ui) -> (Color32, Color32) {
    let p = core_palette::palette(ui.visuals().dark_mode);
    let (face, line) = p.case_over(p.window);
    (c(face), c(line))
}

/// Corner radius of cards and of buttons and fields.
pub const CARD_RADIUS: u8 = 10;
pub const CONTROL_RADIUS: u8 = 6;
/// Space between cards, and inside them.
pub const GAP: f32 = 12.0;
/// A ± bar's stroke through a chart's point: the Dynamic Poise picture's
/// and the Positions Test's charts' (#2085).
pub const PM_BAR_W: f32 = 1.5;
pub const CARD_PADDING: i8 = 16;

/// The readings cards' three rows, 8 apart: the title, the figure and the
/// controls. Every control on them is `CONTROL_H` tall.
pub const TITLE_ROW_H: f32 = 18.0;
pub const FIGURE_ROW_H: f32 = 40.0;
pub const CONTROL_H: f32 = 28.0;
pub const ROW_GAP: f32 = 8.0;
/// A readings card's height at every width, whatever it shows: its three
/// rows and its padding.
pub const READINGS_CARD_H: f32 =
    TITLE_ROW_H + FIGURE_ROW_H + CONTROL_H + 2.0 * ROW_GAP + 2.0 * CARD_PADDING as f32;
/// The size of a readings card's big figure, and on a compact card.
pub const FIGURE_PT: f32 = 32.0;
pub const FIGURE_COMPACT_PT: f32 = 26.0;

const SEMIBOLD: &str = "semibold";
const DISPLAY: &str = "display";

/// Semibold text for headings and emphasis.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// The large figures of the readings.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(DISPLAY.into()))
}

/// The app's fonts, with `system`, the computer's own, for what they lack.
pub fn fonts(system: &[(String, Arc<FontData>)]) -> FontDefinitions {
    let mut f = FontDefinitions::default();
    for (name, bytes) in [
        (
            "inter",
            &include_bytes!("../assets/fonts/Inter-Regular.ttf")[..],
        ),
        (
            "inter-semibold",
            &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..],
        ),
        (
            "inter-display",
            &include_bytes!("../assets/fonts/InterDisplay-SemiBold.ttf")[..],
        ),
        (
            "noto-cjk",
            &include_bytes!("../assets/fonts/NotoSansCJK-Subset.ttf")[..],
        ),
    ] {
        f.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let mut names = Vec::new();
    for (name, data) in system {
        f.font_data.insert(name.clone(), data.clone());
        names.push(name.clone());
    }
    // The Chinese the calibre sources quote comes behind the computer's
    // fonts, so that a name is not drawn half in it and half in theirs.
    names.push("noto-cjk".to_string());
    // egui's own fonts stay behind Inter for anything else it lacks. Its
    // icon font is the last of all: its wide digits and brackets, which
    // Japanese and Chinese are written with, are heavy.
    let mut fallback = Vec::new();
    for family in [FontFamily::Monospace, FontFamily::Proportional] {
        fallback = f.families.remove(&family).unwrap_or_default();
        fallback.retain(|n| n != "emoji-icon-font");
        fallback.extend(names.iter().cloned());
        fallback.push("emoji-icon-font".into());
        f.families.insert(family, fallback.clone());
    }
    let with = |first: &[&str]| {
        let mut v: Vec<String> = first.iter().map(|s| s.to_string()).collect();
        v.extend(fallback.iter().cloned());
        v
    };
    f.families
        .insert(FontFamily::Proportional, with(&["inter"]));
    f.families
        .insert(FontFamily::Name(SEMIBOLD.into()), with(&["inter-semibold"]));
    f.families.insert(
        FontFamily::Name(DISPLAY.into()),
        with(&["inter-display", "inter-semibold"]),
    );
    f
}

fn visuals(p: &Palette, dark: bool) -> egui::Visuals {
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let r = CornerRadius::same(CONTROL_RADIUS);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.separator);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = r;
    for (wv, fill) in [
        (&mut w.inactive, p.control),
        (&mut w.hovered, p.control_hover),
        (&mut w.active, p.control_active),
        (&mut w.open, p.control_hover),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = Stroke::NONE;
        wv.fg_stroke = Stroke::new(1.5_f32, p.text);
        wv.corner_radius = r;
        wv.expansion = 0.0;
    }
    // A hovered field or checkbox shows a ring in the accent colour.
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6));
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.5_f32, p.on_accent);
    v.hyperlink_color = p.accent;
    v.weak_text_color = Some(p.text_secondary);
    v.faint_bg_color = p.control;
    v.extreme_bg_color = p.card;
    v.text_edit_bg_color = Some(p.control);
    v.code_bg_color = p.control;
    v.warn_fg_color = p.text;
    v.error_fg_color = p.bad;
    v.panel_fill = p.window;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0_f32, p.separator);
    v.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    v.menu_corner_radius = CornerRadius::same(8);
    let shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 40 }),
    };
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.indent_has_left_vline = false;
    v.striped = false;
    v
}

fn style(style: &mut egui::Style, dark: bool) {
    let p = palette(dark);
    style.visuals = visuals(p, dark);
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(13.0)),
        (TextStyle::Heading, semibold(17.0)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ]
    .into();
    let s = &mut style.spacing;
    s.item_spacing = Vec2::new(8.0, 6.0);
    s.button_padding = Vec2::new(10.0, 4.0);
    s.interact_size = Vec2::new(24.0, 24.0);
    s.slider_rail_height = 4.0;
    s.combo_height = 300.0;
    // The tallest a menu can first open.
    s.default_area_size.y = 600.0;
    s.menu_margin = Margin::same(6);
    s.window_margin = Margin::same(10);
    s.tooltip_width = 320.0;
    s.icon_width = 16.0;
    s.icon_width_inner = 9.0;
}

/// Every scroll area in the app, built from `area`: scrolled by the
/// wheel or its bar, never by dragging its contents. egui's drag-to-scroll
/// is for touch screens: a fast click, the pointer jumping to a button,
/// read as a flick and coasted the area on, carrying the button from
/// under the pointer (#2113, #2146). egui keeps this per area, not in the
/// style, so every `ScrollArea` is made through here (a test holds every
/// one to it).
pub fn scroll(area: egui::ScrollArea) -> egui::ScrollArea {
    area.scroll_source(egui::scroll_area::ScrollSource {
        drag: false,
        ..egui::scroll_area::ScrollSource::ALL
    })
}

/// Install the fonts and both themes' styles.
pub fn install(ctx: &egui::Context) {
    // A click anywhere else ends a field's edit as the mouse goes down, while
    // the field is still drawn to keep what was typed. By egui's own rule it
    // ends as the click does: by then a later field has the keyboard, or the
    // field is gone, and what was typed is lost (#4477).
    ctx.options_mut(|o| o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Presses);
    ctx.set_fonts(fonts(&[]));
    ctx.add_plugin(crate::name_fonts::NameFonts::new());
    ctx.style_mut_of(Theme::Dark, |s| style(s, true));
    ctx.style_mut_of(Theme::Light, |s| style(s, false));
}

/// A rounded card in the card colour.
pub fn card() -> Frame {
    Frame::new()
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(Margin::same(CARD_PADDING))
}

/// A small, spaced, upper-case caption over a group of settings or a
/// reading.
pub fn caption(text: &str) -> RichText {
    RichText::new(text).font(semibold(12.5))
}

/// What a pane says in place of its empty state while its take is read.
pub fn reading_line(ui: &mut Ui, words: &str) {
    let color = pal(ui).text_secondary;
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(12.0).color(color));
        ui.label(RichText::new(words).small().color(color));
    });
}

/// A small round "?" whose explanation shows while the pointer is on it,
/// and stays open once it's clicked, until a click anywhere else. The one way the app explains itself at length;
/// short hints stay as tooltips on the controls.
pub fn help(ui: &mut Ui, title: &str, paragraphs: &[&str]) -> Response {
    help_with_key(ui, title, paragraphs, &[])
}

/// The side of a [`help`] "?" button: what a title row leaves for it.
pub fn help_size() -> f32 {
    16.0
}

/// The room between the lines of a "?", points; a group's heading has
/// [`HELP_HEADING_ABOVE`] more above it (Hugh, #1520).
const HELP_GAP: f32 = 4.0;
const HELP_HEADING_ABOVE: f32 = 6.0;
/// How far a bullet's or a step's words hang in from its mark, so their
/// wrapped lines align with the words, not the mark.
const HELP_HANG: f32 = 12.0;
/// A "?"'s type size.
const HELP_PT: f32 = 12.5;

/// One line of a "?" text, drawn as its kind says (#1520): the answer
/// and short paragraphs plain, a heading semibold with room above it, a
/// bullet or a step hanging from its mark in tertiary.
fn help_line(ui: &mut Ui, line: crate::help::Line<'_>) {
    use crate::help::Line;
    let plain = |ui: &mut Ui, text: &str| {
        ui.add(egui::Label::new(RichText::new(text).size(HELP_PT)).wrap());
    };
    match line {
        Line::Answer(t) | Line::Paragraph(t) => plain(ui, t),
        Line::Heading(t) => {
            ui.add_space(HELP_HEADING_ABOVE);
            ui.label(RichText::new(t).font(semibold(HELP_PT)));
        }
        Line::Bullet(t) => hanging(ui, "\u{2022}", t),
        Line::Step(n, t) => hanging(ui, n, t),
    }
}

/// `text` hanging from `mark`, the mark in tertiary at the left and the
/// words' every line [`HELP_HANG`] in, or the mark's width and a space
/// where that is wider (a step of two digits).
fn hanging(ui: &mut Ui, mark: &str, text: &str) {
    let tertiary = pal(ui).text_tertiary;
    let font = egui::FontId::proportional(HELP_PT);
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(mark.to_string(), font, tertiary));
    let hang = HELP_HANG.max(galley.size().x + 4.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (r, _) = ui.allocate_exact_size(Vec2::new(hang, galley.size().y), Sense::hover());
        ui.painter().galley(r.min, galley, tertiary);
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).size(HELP_PT)).wrap());
        });
    });
}

/// [`help`], ending with a key to a toolbar: each icon drawn beside its
/// name, so a picture that can't be guessed can be looked up.
pub fn help_with_key(
    ui: &mut Ui,
    title: &str,
    paragraphs: &[&str],
    key: &[(Icon, String)],
) -> Response {
    let p = pal(ui);
    let size = Vec2::splat(help_size());
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let open = help_open(ui, &resp);
    let fill = if open {
        p.accent
    } else if resp.hovered() {
        p.control_active
    } else {
        p.control_hover
    };
    ui.painter().circle_filled(rect.center(), 8.0, fill);
    ui.painter().text(
        rect.center() + Vec2::new(0.0, 0.5),
        egui::Align2::CENTER_CENTER,
        "?",
        semibold(11.0),
        if open { p.on_accent } else { p.text_secondary },
    );
    help_on(ui, resp, (title, paragraphs, key), "the ?")
}

/// Whether the help a click on `resp` opens is open.
pub fn help_open(ui: &Ui, resp: &Response) -> bool {
    egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(resp))
}

/// A "?"'s help on `resp`, whatever was clicked: a "?", or a reading
/// card's caption standing in for one on the narrowest window (Hugh on
/// #1954). Hovering shows its start, and a click on `what` ("the ?", or
/// the caption) keeps it all open.
pub fn help_on(
    ui: &mut Ui,
    resp: Response,
    (title, paragraphs, key): (&str, &[&str], &[(Icon, String)]),
    what: &str,
) -> Response {
    let open = help_open(ui, &resp);
    // Hovering shows the first paragraph, the plain answer, so it covers
    // little; a click shows it all.
    let body = |ui: &mut Ui, pinned: bool| {
        ui.set_max_width(360.0);
        ui.spacing_mut().item_spacing.y = HELP_GAP;
        ui.label(RichText::new(title).font(semibold(14.0)));
        let shown = if pinned { paragraphs.len() } else { 1 };
        for (i, text) in paragraphs[..shown.min(paragraphs.len())].iter().enumerate() {
            help_line(ui, crate::help::line(i, text));
        }
        if pinned && !key.is_empty() {
            help_line(ui, crate::help::Line::Heading("The Toolbar's Icons"));
            let pal = pal(ui);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (icon, name) in key {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        crate::icons::draw(ui.painter(), r, *icon, pal.text_secondary);
                        ui.label(RichText::new(name).size(12.5));
                    });
                }
            });
        }
        if !pinned {
            ui.label(
                RichText::new(if paragraphs.len() > 1 {
                    format!("Click {what} for more.")
                } else {
                    format!("Click {what} to keep this open.")
                })
                .small()
                .color(pal(ui).text_tertiary),
            );
        }
    };
    // Hovering shows the start and moving away hides it; a click keeps
    // all of it open until a click anywhere else.
    let resp = if open {
        resp
    } else {
        resp.on_hover_ui(|ui| body(ui, false))
    };
    // Below the "?", or above it where there is more room there (a pane
    // at the window's foot).
    let screen = ui.ctx().content_rect();
    let below = screen.bottom() - resp.rect.bottom() - 16.0;
    let above = resp.rect.top() - screen.top() - 16.0;
    let up = below < 240.0 && above > below;
    const DOWN: [egui::RectAlign; 2] = [egui::RectAlign::BOTTOM_START, egui::RectAlign::BOTTOM_END];
    const UP: [egui::RectAlign; 2] = [egui::RectAlign::TOP_START, egui::RectAlign::TOP_END];
    let sides: &[egui::RectAlign] = if up { &UP } else { &DOWN };
    egui::Popup::from_toggle_button_response(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(360.0)
        .align(sides[0])
        .align_alternatives(sides)
        .show(|ui| {
            // A long explanation and its key of icons can be taller than
            // the room on its side of the "?": it scrolls from its start,
            // its bar drawn at rest, rather than running off the window's
            // edge.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            let room = if up { above } else { below } - 24.0;
            let mut scroll = self::scroll(egui::ScrollArea::vertical()).max_height(room.max(80.0));
            // Each time it opens, from its title.
            if !open {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            scroll.show(ui, |ui| body(ui, true));
        });
    resp
}

/// How wide [`chip`] draws `text`, its padding included.
pub fn chip_w(ui: &Ui, text: &str) -> f32 {
    let w = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            text.into(),
            FontId::proportional(12.0),
            pal(ui).text_secondary,
        )
        .size()
        .x
    });
    w + 14.0
}

/// A bare warning chip's icon, as wide as it is tall.
pub const CHIP_ICON: f32 = 12.0;

/// A reading's limit in short, in a small rounded chip no wider than
/// `max_w`: its whole sentences show while the pointer is on it, and stay
/// open once it's clicked, as the "?" does. With no `text`, a bare
/// warning chip: the warning icon alone, with the same hover (#1808).
pub fn chip(ui: &mut Ui, text: &str, title: &str, sentences: &[String], max_w: f32) -> Response {
    chip_of(ui, text, false, max_w, |ui, _| {
        chip_title(ui, title);
        for s in sentences {
            chip_sentence(ui, s);
        }
    })
}

/// A chip's popup's title.
pub fn chip_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).font(semibold(14.0)));
}

/// A sentence in a chip's popup.
pub fn chip_sentence(ui: &mut Ui, s: &str) {
    ui.add(egui::Label::new(RichText::new(s).size(12.5)).wrap());
}

/// [`chip`], its popup drawn by `body`, told whether it was clicked open
/// or only shows on hover; in the accent colour with `accent`, where the
/// click offers something to do.
pub fn chip_of(
    ui: &mut Ui,
    text: &str,
    accent: bool,
    max_w: f32,
    body: impl Fn(&mut Ui, bool),
) -> Response {
    let p = pal(ui);
    let ink = if accent {
        p.on_accent
    } else {
        p.text_secondary
    };
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(12.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width((max_w - 14.0).max(8.0));
    let galley = ui.painter().layout_job(job);
    let inner = if text.is_empty() {
        CHIP_ICON
    } else {
        galley.size().x
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(inner + 14.0, 18.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let fill = if accent {
        p.accent
    } else if open {
        p.control_active
    } else if resp.hovered() {
        p.control_hover
    } else {
        p.control
    };
    ui.painter().rect_filled(rect, CornerRadius::same(9), fill);
    if text.is_empty() {
        let icon = egui::Rect::from_center_size(rect.center(), Vec2::splat(CHIP_ICON));
        alert_icon(ui.painter(), icon, Alert::Warning, p);
    } else {
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, ink);
    }
    let body = |open: bool| {
        let body = &body;
        move |ui: &mut Ui| {
            ui.set_max_width(320.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            body(ui, open);
        }
    };
    let resp = if open {
        resp
    } else {
        resp.on_hover_ui(body(false))
    };
    egui::Popup::from_toggle_button_response(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(320.0)
        .show(body(true));
    resp
}

/// A row in a settings card: the name on the left (with its hint on hover)
/// and the control after it, lined up with the rows above and below.
pub fn row<R>(
    ui: &mut Ui,
    label: &str,
    hint: Option<&str>,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    if in_toolbar(ui) {
        // In a pane's toolbar: the name in small grey type just before
        // its control, kept together. A setting that didn't fit last
        // frame starts a new line, so nothing runs off the pane's edge.
        return ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let l = ui.label(
                    RichText::new(label)
                        .size(12.0)
                        .color(pal(ui).text_secondary),
                );
                if let Some(h) = hint {
                    l.on_hover_text(h);
                }
                control(ui)
            })
            .inner;
    }
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(LABEL_W, 24.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            pal(ui).text,
        );
        if let Some(h) = hint {
            resp.on_hover_text(h);
        }
        control(ui)
    })
    .inner
}

/// Width of the names in a settings card.
pub const LABEL_W: f32 = 92.0;

/// Settings' groups are no wider than this.
pub const GROUP_W: f32 = 560.0;

/// A settings row's height, without a caption that wraps.
pub const GROUP_ROW_H: f32 = 48.0;

/// What sits under a settings row's name: its caption, or a message about
/// the setting in the caption's place. Each is shown whole, wrapping.
#[derive(Debug, Clone, Copy)]
pub enum Caption<'a> {
    None,
    Text(&'a str),
    Alert(Alert, &'a str),
    /// An alert in one short line, the whole of it in the line's hover
    /// (Hugh 197 on #3246): the system's own words stay off the face.
    Short(Alert, &'a str, &'a str),
}

/// `text` cut in the middle with "…" to fit `w` points in `font`, keeping
/// its start and its end, where similar names differ, as in "(2)".
pub fn middle_cut(ui: &Ui, text: &str, font: &egui::FontId, w: f32) -> String {
    let width = |t: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    if width(text) <= w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |keep: usize| {
        let head = keep.div_ceil(2);
        let tail = keep / 2;
        let mut s: String = chars[..head].iter().collect();
        s.push('…');
        s.extend(&chars[chars.len() - tail..]);
        s
    };
    // The most characters kept that still fit.
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&cut(mid)) <= w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    cut(lo)
}

/// A settings row's name's size, and its caption's (Hugh 197 on #3240).
pub const ROW_NAME_PT: f32 = 15.0;
pub const CAPTION_PT: f32 = 13.0;

/// A settings row's name, with its hover, and its caption under it.
fn name_and_caption(ui: &mut Ui, label: &str, caption: Caption, hint: &str) {
    let p = pal(ui);
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.add(egui::Label::new(RichText::new(label).size(ROW_NAME_PT).color(p.text)).wrap())
        .on_hover_text(hint);
    match caption {
        Caption::None => {}
        Caption::Text(t) => {
            ui.add(
                egui::Label::new(RichText::new(t).size(CAPTION_PT).color(p.text_secondary)).wrap(),
            );
        }
        Caption::Alert(kind, t) => {
            alert_caption(ui, kind, t);
        }
        Caption::Short(kind, t, whole) => {
            alert_caption(ui, kind, t).on_hover_text(whole);
        }
    }
}

/// An alert caption: whole, wrapping as a caption does, its icon level
/// with the first line: a warning is never cut with "…" (#2965).
fn alert_caption(ui: &mut Ui, kind: Alert, t: &str) -> egui::Response {
    let p = pal(ui);
    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
        alert_icon(ui.painter(), rect.translate(Vec2::new(0.0, 1.0)), kind, p);
        ui.add(egui::Label::new(RichText::new(t).size(CAPTION_PT).color(p.text_secondary)).wrap())
    })
    .inner
}

/// A titled group of settings: the title in small secondary text above a
/// rounded panel no wider than [`GROUP_W`], its rows apart by hairlines.
/// `help`, when given, is a "?" beside the title.
pub fn group<R>(
    ui: &mut Ui,
    title: &str,
    help_text: Option<&[&str]>,
    add: impl FnOnce(&mut Group<'_>) -> R,
) -> R {
    group_title(ui, title, None, help_text);
    group_panel(ui, add)
}

/// A [`group`]'s title line: its words in small grey, after `mark` (an
/// icon in its colour, a station's, #3225) where given, then its help.
pub fn group_title(
    ui: &mut Ui,
    title: &str,
    mark: Option<(Icon, Color32)>,
    help_text: Option<&[&str]>,
) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        if let Some((icon, c)) = mark {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(GROUP_ICON), Sense::hover());
            crate::icons::draw(ui.painter(), rect, icon, c);
        }
        ui.label(
            RichText::new(title)
                .font(display(GROUP_TITLE_PT))
                .color(p.text),
        );
        if let Some(h) = help_text {
            help(ui, title, h);
        }
    });
}

/// A group title's icon ([`group_title`]).
const GROUP_ICON: f32 = 18.0;

/// A settings row's icon ([`Group::icon_row`]).
const ROW_ICON: f32 = 20.0;

/// A group title's size (Hugh 197 on #3240).
pub const GROUP_TITLE_PT: f32 = 19.0;

/// A [`group`]'s rounded panel and rows, for a group whose title line is
/// drawn by its caller (one that opens and closes, say).
pub fn group_panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Group<'_>) -> R) -> R {
    let w = ui.available_width().min(GROUP_W);
    group_panel_w(ui, w, add)
}

/// A [`group`] across the room it is given, not held to [`GROUP_W`]:
/// Settings' General page lays its own columns (#3240).
pub fn wide_group<R>(
    ui: &mut Ui,
    title: &str,
    help_text: Option<&[&str]>,
    add: impl FnOnce(&mut Group<'_>) -> R,
) -> R {
    group_title(ui, title, None, help_text);
    let w = ui.available_width();
    group_panel_w(ui, w, add)
}

/// A settings panel's fill: a step off the window it sits on, lighter in
/// the dark theme, the window's grey on a white one in the light. A
/// group's panel and a station's card (#3240) both use it.
pub fn panel_fill(ui: &Ui) -> Color32 {
    let p = pal(ui);
    if ui.visuals().dark_mode {
        lerp_color(p.card, p.control, 0.5)
    } else {
        p.window
    }
}

/// A [`group`]'s rows in the room `ui` has, with no panel of their own:
/// a station's card holds them (#3240).
pub fn rows<R>(ui: &mut Ui, add: impl FnOnce(&mut Group<'_>) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        add(&mut Group { ui, rows: 0 })
    })
    .inner
}

/// A [`group_panel`] `w` wide.
fn group_panel_w<R>(ui: &mut Ui, w: f32, add: impl FnOnce(&mut Group<'_>) -> R) -> R {
    let fill = panel_fill(ui);
    let out = Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            add(&mut Group { ui, rows: 0 })
        })
        .inner;
    ui.add_space(14.0);
    out
}

/// The rows of a [`group`].
pub struct Group<'a> {
    pub ui: &'a mut Ui,
    rows: usize,
}

impl Group<'_> {
    /// A hairline above each row but the first.
    fn next(&mut self) {
        if self.rows > 0 {
            let r = self.ui.available_rect_before_wrap();
            let y = r.top();
            // Darker than the group in the dark theme; the separator grey
            // on the light theme's.
            let p = pal(self.ui);
            let ink = if self.ui.visuals().dark_mode {
                p.card
            } else {
                p.separator
            };
            self.ui
                .painter()
                .hline(r.x_range(), y, Stroke::new(1.0_f32, ink));
        }
        self.rows += 1;
    }

    /// A row: the name at the left with its caption under it, and the
    /// control at the right of the same row; `hint` on the name.
    pub fn row<R>(
        &mut self,
        label: &str,
        caption: Caption,
        hint: &str,
        control: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        self.marked_row(None, label, caption, hint, control)
    }

    /// A [`Group::row`] led by `icon`, in the text's colour (Settings'
    /// General page, Hugh 197 on #3240).
    pub fn icon_row<R>(
        &mut self,
        icon: Icon,
        label: &str,
        caption: Caption,
        hint: &str,
        control: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        self.marked_row(Some(icon), label, caption, hint, control)
    }

    fn marked_row<R>(
        &mut self,
        mark: Option<Icon>,
        label: &str,
        caption: Caption,
        hint: &str,
        control: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        self.next();
        let ui = &mut *self.ui;
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new(w, GROUP_ROW_H),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(w, GROUP_ROW_H));
                ui.spacing_mut().item_spacing.x = 8.0;
                // The control laid left to right at the right edge, in the
                // width it took last frame, so a row of buttons or a
                // segmented control keeps its order.
                let id = ui.id().with(("group row", label));
                let was = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
                let r = ui.allocate_ui_with_layout(
                    Vec2::new(was, GROUP_ROW_H),
                    Layout::left_to_right(Align::Center),
                    control,
                );
                let took = r.response.rect.width();
                if (took - was).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(id, took));
                    ui.ctx().request_repaint();
                }
                let out = r.inner;
                ui.add_space(8.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if let Some(icon) = mark {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(ROW_ICON), Sense::hover());
                        crate::icons::draw(ui.painter(), rect, icon, pal(ui).text);
                        ui.add_space(4.0);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        // A name alone sits level with its control, in the
                        // middle of the row.
                        let name_h = ui
                            .fonts_mut(|f| f.row_height(&egui::FontId::proportional(ROW_NAME_PT)));
                        ui.add_space(if matches!(caption, Caption::None) {
                            (GROUP_ROW_H - name_h) / 2.0
                        } else {
                            6.0
                        });
                        name_and_caption(ui, label, caption, hint);
                        ui.add_space(6.0);
                    });
                });
                out
            },
        )
        .inner
    }

    /// A row with its control on its own line under the name and caption,
    /// across the group: for a control whose words vary in length, such as
    /// a device's name, so the row never moves as they change.
    pub fn row_under<R>(
        &mut self,
        label: &str,
        caption: Caption,
        hint: &str,
        control: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        self.next();
        let ui = &mut *self.ui;
        ui.add_space(6.0);
        let out = ui
            .scope(|ui| {
                name_and_caption(ui, label, caption, hint);
                ui.add_space(6.0);
                ui.horizontal(control).inner
            })
            .inner;
        ui.add_space(8.0);
        out
    }

    /// A row of its own: whatever `add` draws, across the group.
    pub fn whole<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        self.next();
        let ui = &mut *self.ui;
        ui.add_space(8.0);
        let out = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                add(ui)
            })
            .inner;
        ui.add_space(8.0);
        out
    }
}

/// A row with a name on the left and a switch on the right. True when the
/// switch was flipped.
pub fn switch_row(ui: &mut Ui, label: &str, on: &mut bool, hint: &str) -> bool {
    if in_toolbar(ui) {
        // In a pane's toolbar a switch is a button that stays pressed
        // while it is on.
        return toggle(ui, label, on).on_hover_text(hint).changed();
    }
    ui.horizontal(|ui| {
        let l = ui.add(egui::Label::new(label).sense(Sense::click()));
        let flip_by_label = l.clicked();
        // A dimmed switch says why in its hover too.
        l.on_hover_text(hint).on_disabled_hover_text(hint);
        let r = ui
            .with_layout(Layout::right_to_left(Align::Center), |ui| switch(ui, on))
            .inner
            .on_hover_text(hint)
            .on_disabled_hover_text(hint);
        if flip_by_label {
            *on = !*on;
        }
        r.changed() || flip_by_label
    })
    .inner
}

/// An on/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let size = Vec2::new(34.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, "")
    });
    if ui.is_rect_visible(rect) {
        let p = pal(ui);
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let off = if resp.hovered() {
            p.control_active
        } else {
            p.control_hover
        };
        let track = lerp_color(off, p.accent, t);
        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, track);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        let c = egui::pos2(x, rect.center().y);
        ui.painter().circle_filled(
            c + Vec2::new(0.0, 0.5),
            radius - 2.0,
            Color32::from_black_alpha(40),
        );
        ui.painter().circle_filled(c, radius - 2.5, Color32::WHITE);
    }
    resp
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// A segmented control: one of a few choices, the selected one raised.
/// With two choices a click anywhere on it switches to the other, so it can
/// be flipped back and forth without moving the pointer. True when the
/// choice changed.
/// A pop-up menu's item: the one in use carries a ✓ before its words,
/// and the highlight is the pointer's alone, as in a macOS pop-up.
pub fn menu_item(ui: &mut Ui, on: bool, words: impl Into<String>) -> Response {
    ui.add(egui::Button::new(ticked(on, words)).frame_when_inactive(false))
}

/// A menu item's words, with the ✓ that marks the current one.
fn ticked(on: bool, words: impl Into<String>) -> String {
    let words = words.into();
    if on {
        format!("✓ {words}")
    } else {
        words
    }
}

pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str, &str)],
) -> bool {
    if in_toolbar(ui) {
        return ui
            .horizontal(|ui| segmented_body(ui, value, choices, SEGMENT_H))
            .inner;
    }
    segmented_body(ui, value, choices, SEGMENT_H)
}

/// A segment's height in [`segmented`].
const SEGMENT_H: f32 = 20.0;

/// [`segmented`] small enough for a card's title row
/// ([`TITLE_ROW_H`]): the Current Position card's 6 | 10.
pub fn segmented_in_title<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str, &str)],
) -> bool {
    segmented_body(ui, value, choices, TITLE_ROW_H - 4.0)
}

fn segmented_body<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str, &str)],
    h: f32,
) -> bool {
    let pad = if h < SEGMENT_H { 6.0 } else { 10.0 };
    segmented_padded(ui, value, choices, (h, pad))
}

/// [`segmented_body`] `h` tall, each segment's words `pad` in from its
/// sides.
fn segmented_padded<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str, &str)],
    (h, pad): (f32, f32),
) -> bool {
    let p = pal(ui);
    let mut changed = false;
    Frame::new()
        .fill(p.control)
        .corner_radius(CornerRadius::same(CONTROL_RADIUS + 1))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.min(h);
                ui.spacing_mut().button_padding = if h < SEGMENT_H {
                    Vec2::new(pad, 0.0)
                } else {
                    Vec2::new(pad, 2.0)
                };
                let two = choices.len() == 2;
                for (i, &(v, label, hint)) in choices.iter().enumerate() {
                    let selected = *value == v;
                    let text = if selected {
                        RichText::new(label).font(semibold(12.5)).color(p.text)
                    } else {
                        RichText::new(label).size(12.5).color(p.text_secondary)
                    };
                    let b = egui::Button::new(text)
                        .fill(if selected { p.raised } else { p.control })
                        .stroke(Stroke::NONE)
                        .frame_when_inactive(selected)
                        .corner_radius(CornerRadius::same(CONTROL_RADIUS - 1))
                        .min_size(Vec2::new(0.0, h));
                    let mut r = ui.add(b);
                    let other = if two { choices[1 - i] } else { choices[i] };
                    if two && selected {
                        let flip = format!("Click to switch to {}", other.1);
                        r = r.on_hover_text(if hint.is_empty() {
                            flip
                        } else {
                            format!("{hint}. {flip}.")
                        });
                    } else if !hint.is_empty() {
                        r = r.on_hover_text(hint);
                    }
                    if r.clicked() {
                        if !selected {
                            *value = v;
                            changed = true;
                        } else if two {
                            *value = other.0;
                            changed = true;
                        }
                    }
                }
            });
        });
    changed
}

/// The button for the one thing to do next: filled with the accent colour.
pub fn primary(ui: &Ui, text: &str) -> egui::Button<'static> {
    let p = pal(ui);
    egui::Button::new(RichText::new(text).font(semibold(13.0)).color(p.on_accent))
        .fill(p.accent)
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(84.0, 26.0))
}

/// A button of the same size as the primary one, without its colour.
pub fn secondary(_ui: &Ui, text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).font(semibold(13.0)))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(84.0, 26.0))
}

/// A button that stops, deletes or discards: a plain word button whose
/// word says what is lost, never filled and never red.
pub fn destructive(ui: &Ui, text: &str) -> egui::Button<'static> {
    secondary(ui, text)
}

/// What a button in a dialog's button row does, which says where it sits
/// (as a Mac dialog lays them out): the default rightmost, Cancel to its
/// left, others to the left of Cancel, and a button that throws something
/// away at the far left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Filled; Return presses it.
    Default,
    /// Filled, in the default's place, but Return doesn't press it: a
    /// press must be meant (a plan's Resume, #4789).
    Go,
    /// Beside the default; Esc never presses it (Esc is the E-STOP,
    /// #3285).
    Cancel,
    Other,
    /// Throws something away: far from the default.
    Destructive,
}

/// One button in a dialog's button row.
#[derive(Debug, Clone, Copy)]
pub struct DialogButton<'a> {
    pub role: Role,
    pub label: &'a str,
    pub hint: &'a str,
    /// Greyed out, saying why on hover, when not.
    pub enabled: Result<(), &'a str>,
}

impl<'a> DialogButton<'a> {
    pub fn new(role: Role, label: &'a str, hint: &'a str) -> Self {
        Self {
            role,
            label,
            hint,
            enabled: Ok(()),
        }
    }

    /// Greyed out, with `why` on hover, unless `on`.
    pub fn enabled_unless(mut self, on: bool, why: &'a str) -> Self {
        self.enabled = if on { Ok(()) } else { Err(why) };
        self
    }
}

/// A dialog's button row along its foot: each button where its role puts
/// it, all of one height. Return presses the default button (when it is
/// enabled and no field has the keyboard).
/// Returns the index in `buttons` of the one pressed.
pub fn dialog_buttons(ui: &mut Ui, buttons: &[DialogButton<'_>]) -> Option<usize> {
    let mut hit = None;
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(w, 26.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            hit = dialog_buttons_right(ui, buttons);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                for (i, b) in buttons.iter().enumerate() {
                    if b.role == Role::Destructive && dialog_button(ui, b) {
                        hit = Some(i);
                    }
                }
            });
        },
    );
    hit.or_else(|| dialog_keys(ui, buttons))
}

/// The right-hand part of a dialog's button row, for a row with more in
/// it, inside a right-to-left layout: the default, then Cancel, then the
/// others. Destructive buttons are left to the caller's left side.
pub fn dialog_buttons_right(ui: &mut Ui, buttons: &[DialogButton<'_>]) -> Option<usize> {
    let mut hit = None;
    for role in [Role::Default, Role::Go, Role::Cancel, Role::Other] {
        for (i, b) in buttons.iter().enumerate() {
            if b.role == role && dialog_button(ui, b) {
                hit = Some(i);
            }
        }
    }
    hit
}

/// Was a drop-down or menu open as this pass began? A drop-down closed
/// this pass by the key that reached it is already shut by the button
/// row: the row records, per dialog layer, what it saw
/// each pass and reads the pass before (#2377).
fn menu_was_open(ui: &Ui) -> bool {
    let id = egui::Id::new("dialog menu open").with(ui.layer_id());
    let pass = ui.ctx().cumulative_pass_nr();
    let was = ui
        .data(|d| d.get_temp::<(u64, bool)>(id))
        .is_some_and(|(last, open)| open && last + 1 == pass);
    let open = egui::Popup::is_any_open(ui.ctx());
    ui.data_mut(|d| d.insert_temp(id, (pass, open)));
    was
}

/// Return on a dialog's button row presses its default button. While a
/// drop-down or menu is open Return is the menu's, and never reaches the
/// dialog (#2377); nor does it reach one behind another. Esc is the
/// E-STOP alone (#3285): it never reaches a dialog.
pub fn dialog_keys(ui: &Ui, buttons: &[DialogButton<'_>]) -> Option<usize> {
    let menu_was_open = menu_was_open(ui);
    let free = ui.memory(|m| m.focused().is_none()) && takes_keys(ui.ctx(), ui.layer_id());
    let find = |role| {
        buttons
            .iter()
            .position(|b| b.role == role && b.enabled.is_ok())
    };
    if free && !menu_was_open && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        return find(Role::Default);
    }
    None
}

fn dialog_button(ui: &mut Ui, b: &DialogButton<'_>) -> bool {
    let button = match b.role {
        Role::Default | Role::Go => primary(ui, b.label),
        Role::Destructive => destructive(ui, b.label),
        Role::Cancel | Role::Other => secondary(ui, b.label),
    };
    let r = ui.add_enabled(b.enabled.is_ok(), button);
    let r = if b.hint.is_empty() {
        r
    } else {
        r.on_hover_text(b.hint)
    };
    match b.enabled {
        Err(why) => r.on_disabled_hover_text(why).clicked(),
        Ok(()) => r.clicked(),
    }
}

/// Grid marks for a plot, all of one step so every grid line and label is
/// drawn alike: the first step of `ladder` (1, 2 and 5 times powers of ten
/// when empty) at least `min_px` points apart. 80 points is what the plot
/// needs to show every label along a horizontal axis at full strength, 30
/// along a vertical one.
pub fn even_grid(
    input: egui_plot::GridInput,
    min_px: f64,
    ladder: &[f64],
) -> Vec<egui_plot::GridMark> {
    // The plot's base step is the value of its 8-point minimum spacing.
    let want = (input.base_step_size / 8.0 * min_px).max(1e-12);
    let step = if ladder.is_empty() {
        timegrapher_core::chart_scale::round_step(want)
    } else {
        ladder
            .iter()
            .copied()
            .find(|&s| s >= want)
            .unwrap_or(*ladder.last().unwrap())
    };
    let (lo, hi) = input.bounds;
    let mut k = (lo / step).ceil();
    let mut marks = Vec::new();
    while k * step <= hi && marks.len() < 400 {
        marks.push(egui_plot::GridMark {
            value: k * step,
            step_size: step,
        });
        k += 1.0;
    }
    marks
}

/// The vertical grid of a short chart: [`even_grid`], closer together on a
/// chart too short for two labels 30 points apart, down to 14 (a small
/// label's height).
pub fn short_y_grid(input: egui_plot::GridInput) -> Vec<egui_plot::GridMark> {
    let at = |px: f64| {
        let again = egui_plot::GridInput {
            bounds: input.bounds,
            base_step_size: input.base_step_size,
        };
        even_grid(again, px, &[])
    };
    [24.0, 19.0, 14.0]
        .into_iter()
        .map(at)
        .find(|m| m.len() >= 2)
        .unwrap_or_else(|| at(30.0))
}

/// Whether an axis mark at `value` lies within `left` of the start of
/// `range` or `right` of its end, each a fraction of the range: where a
/// label on it would run past that end of the plot.
pub fn near_an_end(
    value: f64,
    range: &std::ops::RangeInclusive<f64>,
    left: f64,
    right: f64,
) -> bool {
    let (a, b) = (*range.start(), *range.end());
    b > a && ((value - a) < left * (b - a) || (b - value) < right * (b - a))
}

/// An axis label, or none when its mark is within `frac` of the plot's
/// right end, where half of it would be cut off.
pub fn clear_of_right_edge(
    text: String,
    value: f64,
    range: &std::ops::RangeInclusive<f64>,
    frac: f64,
) -> String {
    if near_an_end(value, range, f64::NEG_INFINITY, frac) {
        String::new()
    } else {
        text
    }
}

/// An axis label along the bottom of a plot `plot_w` points wide, or none
/// where, centred on its mark, it would run past either end: off the right
/// of the pane, or into the labels up the left.
pub fn clear_of_ends(
    text: String,
    value: f64,
    range: &std::ops::RangeInclusive<f64>,
    plot_w: f64,
) -> String {
    // Half the label: a small axis character is about 7 points wide.
    let half = text.chars().count() as f64 * 3.5 / plot_w;
    if near_an_end(value, range, half, half) {
        String::new()
    } else {
        text
    }
}

/// Steps for a time axis in seconds: whole seconds, minutes and hours.
pub const TIME_STEPS: [f64; 22] = [
    0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0,
    3600.0, 7200.0, 10800.0, 21600.0, 43200.0, 86400.0, 172800.0,
];

/// A coloured dot, the key to a line or side. Its response joins the
/// label beside it (`Response::union`), so its hover text shows over both.
pub fn dot(ui: &mut Ui, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
    resp
}

/// A short dashed line of two colours, for a key beside a line drawn
/// that way.
pub fn dash(ui: &mut Ui, a: Color32, b: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(16.0, 14.0), Sense::hover());
    let y = rect.center().y;
    for i in 0..4 {
        let x = rect.left() + i as f32 * 4.0;
        ui.painter().line_segment(
            [egui::pos2(x, y), egui::pos2(x + 4.0, y)],
            Stroke::new(2.0_f32, if i % 2 == 0 { a } else { b }),
        );
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shared gutter (#3013): a pass whose widest label outgrows the
    /// gutter it was drawn at asks for another pass, so every plot takes
    /// the width at once; a pass that doesn't, asks for none. The time
    /// panes' keeps the widest ever; the FFT rows' follows the last pass.
    #[test]
    fn a_gutter_that_grows_redraws_and_keeps_as_it_says() {
        for keeps in [Keeps::Widest, Keeps::LastPass] {
            let ctx = egui::Context::default();
            let id = egui::Id::new("gutter under test");
            // Each pass notes one label and reports whether it asked to
            // redraw, the width it drew at (read after its note, as a
            // row drawn after another reads it), and the width the next
            // pass draws at.
            let pass = |w: f32| {
                let _ = ctx.run(egui::RawInput::default(), |_| {});
                let mut drawn = 0.0;
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    note_gutter_width(ctx, id, keeps, w);
                    drawn = gutter_width(ctx, id, keeps);
                });
                let redraw = ctx.has_requested_repaint();
                let _ = ctx.run(egui::RawInput::default(), |_| {});
                (redraw, drawn, gutter_width(&ctx, id, keeps))
            };
            let widest = keeps == Keeps::Widest;
            assert_eq!(pass(30.0), (true, 0.0, 30.0), "{widest}");
            assert_eq!(pass(30.0), (false, 30.0, 30.0));
            assert_eq!(pass(50.0), (true, 30.0, 50.0));
            let narrower = if widest { 50.0 } else { 20.0 };
            assert_eq!(pass(20.0), (false, 50.0, narrower));
            assert_eq!(pass(20.0), (false, narrower, narrower));
        }
    }

    /// A gap that is the first of the "…" menu's folded controls draws no
    /// line, so the menu opens on a control, never an empty row (Walter,
    /// #1718); a gap further down still does.
    #[test]
    fn a_folded_menu_opens_without_a_line() {
        let ctx = egui::Context::default();
        for (folded, lines) in [(vec!["|0", "a"], 0), (vec!["a", "|0"], 1)] {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    set_bar(
                        ui,
                        Some(Bar {
                            title: "t".into(),
                            menu: Some(()),
                            folded: folded.iter().map(|s| s.to_string()).collect(),
                            ..Default::default()
                        }),
                    );
                    bar_gap(ui);
                    set_bar(ui, None);
                });
            });
            let drawn = out
                .shapes
                .iter()
                .filter(|c| matches!(c.shape, egui::Shape::LineSegment { .. }))
                .count();
            assert_eq!(drawn, lines, "{folded:?}");
        }
    }

    /// The time panes' gutter fits the widest value label drawn, padded,
    /// never under its least, and doesn't narrow again (#1225).
    #[test]
    fn the_time_gutter_fits_the_widest_label_and_only_grows() {
        let ctx = egui::Context::default();
        let label = |w: f32| egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, 10.0));
        let mut seen = Vec::new();
        for drawn in [vec![], vec![20.0, 52.0], vec![30.0], vec![]] {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                seen.push(time_gutter(ctx));
                for w in &drawn {
                    note_gutter_label(ctx, label(*w));
                }
            });
        }
        assert_eq!(
            seen,
            [GUTTER_MIN, GUTTER_MIN, 52.0 + GUTTER_PAD, 52.0 + GUTTER_PAD]
        );
    }

    /// A dialog's button row as on a Mac, whatever order the buttons are
    /// given in: the default rightmost, Cancel to its left, others left of
    /// Cancel, a button that throws something away at the far left. Return
    /// presses the default (not while greyed out).
    #[test]
    fn a_dialog_row_puts_each_button_where_its_role_says() {
        let ctx = egui::Context::default();
        install(&ctx);
        let buttons = [
            DialogButton::new(Role::Destructive, "Don't Save", ""),
            DialogButton::new(Role::Cancel, "Cancel", ""),
            DialogButton::new(Role::Other, "Elsewhere…", ""),
            DialogButton::new(Role::Default, "Save…", ""),
        ];
        let run = |keys: &[egui::Key], buttons: &[DialogButton]| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(600.0, 200.0),
                )),
                events: keys
                    .iter()
                    .map(|&key| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Default::default(),
                    })
                    .collect(),
                ..Default::default()
            };
            let mut hit = None;
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    hit = dialog_buttons(ui, buttons);
                });
            });
            let mut at = std::collections::HashMap::new();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    at.insert(t.galley.text().to_string(), t.pos.x);
                }
            }
            (hit, at)
        };
        let (hit, at) = run(&[], &buttons);
        assert_eq!(hit, None);
        let x = |n: &str| at[n];
        assert!(x("Don't Save") < 100.0, "{at:?}");
        assert!(x("Don't Save") < x("Elsewhere…"));
        assert!(x("Elsewhere…") < x("Cancel"));
        assert!(x("Cancel") < x("Save…"));
        assert!(x("Save…") > 450.0, "{at:?}");
        assert_eq!(run(&[egui::Key::Enter], &buttons).0, Some(3));
        let mut greyed = buttons;
        greyed[3] = greyed[3].enabled_unless(false, "Fill it in first");
        assert_eq!(run(&[egui::Key::Enter], &greyed).0, None);
    }

    #[test]
    fn fonts_load_and_lay_out() {
        let ctx = egui::Context::default();
        install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label(RichText::new("+12.3 ±0.5 ms 275° −1").font(display(40.0)));
                ui.label(RichText::new("Tick 276°").font(semibold(13.0)));
            });
        });
    }

    /// Every character the calibre table and its Specs line show has a
    /// glyph in every text family, so none is drawn as a box. A new character fails here:
    /// rerun assets/fonts/cjk_subset.py.
    #[test]
    fn every_character_in_the_calibre_data_has_a_glyph() {
        let mut text = String::new();
        for c in timegrapher_core::calibres::all() {
            for s in [&c.calibre, &c.maker, &c.confidence]
                .into_iter()
                .chain(&c.family)
                .chain(&c.sources)
                .chain(&c.notes)
            {
                text.push_str(s);
            }
            // The Specs line's words come from core's code, not the data
            // (#3242).
            text.extend(timegrapher_core::calibre_specs::specs_line(c));
        }
        let mut chars: Vec<char> = text.chars().filter(|ch| !ch.is_control()).collect();
        chars.sort_unstable();
        chars.dedup();
        let ctx = egui::Context::default();
        install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for font in [
                    egui::FontId::proportional(13.0),
                    semibold(13.0),
                    display(13.0),
                ] {
                    let missing: String = ui.fonts_mut(|f| {
                        chars
                            .iter()
                            .filter(|&&ch| !f.has_glyph(&font, ch))
                            .collect()
                    });
                    assert!(missing.is_empty(), "{font:?} has no glyph for {missing}");
                }
            });
        });
    }

    #[test]
    fn a_two_way_control_flips_from_either_half() {
        // Click the selected half: it switches to the other.
        let ctx = egui::Context::default();
        install(&ctx);
        let mut v = false;
        let frame = |events: Vec<egui::Event>, v: &mut bool| {
            let mut rect = egui::Rect::NOTHING;
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(400.0, 200.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = ui.horizontal(|ui| {
                        segmented(ui, v, &[(false, "Stacked", ""), (true, "Beside", "")]);
                    });
                    rect = r.response.rect;
                });
            });
            rect
        };
        let rect = frame(vec![], &mut v);
        // The left half is "Stacked", which is selected.
        let at = egui::pos2(rect.left() + 20.0, rect.center().y);
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(at)], &mut v);
        frame(vec![click(true)], &mut v);
        frame(vec![click(false)], &mut v);
        assert!(v, "clicking the selected half switches to the other");
    }

    #[test]
    fn text_stands_out_from_its_card() {
        // Rough luminance contrast between text and card, both themes.
        for p in [&DARK, &LIGHT] {
            assert!(contrast(p.text, p.card) > 12.0);
            assert!(contrast(p.text_secondary, p.card) > 4.5);
            assert!(contrast(p.tick, p.card) > 3.0);
            assert!(contrast(p.tock, p.card) > 3.0);
            assert!(contrast(p.on_accent, p.accent) > 3.0);
        }
    }
}

/// Whether controls are being drawn into a pane's toolbar row, where they
/// sit side by side as icons rather than one above another with words.
pub fn in_toolbar(ui: &Ui) -> bool {
    bar(ui).is_some_and(|b| b.menu.is_none())
}

/// A pane toolbar being drawn: which pass it is and what it folds.
#[derive(Clone, Default)]
struct Bar {
    /// The toolbar's name, which its widths are kept under.
    title: String,
    /// `Some` while drawing the "…" menu, holding nothing; `None` for the
    /// row.
    menu: Option<()>,
    /// The controls that didn't fit the row this frame, by key.
    folded: Vec<String>,
    /// The keys met so far this pass, in order.
    met: Vec<String>,
    /// Inside a control: what it holds is drawn as it is, not folded.
    depth: u32,
    /// The keys that never fold, met so far this pass.
    keep: Vec<String>,
    /// The next control met never folds: see [`keep_next`].
    keep_next: bool,
    /// Each icon met in the row, with its name, for the "?"'s key.
    icons: Vec<(Icon, String)>,
}

fn bar_id() -> egui::Id {
    egui::Id::new("pane toolbar")
}

fn bar(ui: &Ui) -> Option<Bar> {
    ui.ctx().data(|d| d.get_temp::<Bar>(bar_id()))
}

fn set_bar(ui: &Ui, b: Option<Bar>) {
    ui.ctx().data_mut(|d| match b {
        Some(b) => d.insert_temp(bar_id(), b),
        None => d.remove::<Bar>(bar_id()),
    });
}

/// The widths of a toolbar's controls, last measured, and their order.
fn widths_id(title: &str) -> egui::Id {
    egui::Id::new(("pane toolbar widths", title))
}

/// Rough luminance contrast between two colours (WCAG's sum), for the
/// tests.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let f = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// What the toolbars drew in the latest pass that drew one, as
/// "Pane/Control", or "Pane/…" for a "…" menu, each with where: for the
/// tests, which can't see hover text.
#[cfg(test)]
pub fn tools_drawn_at(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.data(|d| d.get_temp::<(u64, Vec<(String, egui::Rect)>)>(egui::Id::new("tools drawn")))
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// The names of what [`tools_drawn_at`] lists.
#[cfg(test)]
pub fn tools_drawn(ctx: &egui::Context) -> Vec<String> {
    tools_drawn_at(ctx).into_iter().map(|(k, _)| k).collect()
}

/// A gutter's widest value label, by pass: plots set one under another
/// share one left gutter, so their across axes line up. The time panes'
/// (the strip lying across and the charts) is one; the Steadiness FFT
/// rows' another (#3013).
#[derive(Clone, Copy, Default)]
struct Gutter {
    pass: u64,
    /// This pass's widest so far.
    widest: f32,
    /// The widest of the passes before, as the gutter's [`Keeps`] says.
    last: f32,
}

/// What a gutter keeps from the passes before.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Keeps {
    /// The widest label of every pass: it only grows, so a pan or zoom
    /// whose labels are narrower doesn't shift the axes under the pointer.
    Widest,
    /// The last pass's widest: it follows labels that change with a
    /// switch (the FFT's Timing) both ways.
    LastPass,
}

/// The widest label gutter `id` holds for this pass, label and margins,
/// points: the passes before as `keeps` says; 0 when none was noted.
pub fn gutter_width(ctx: &egui::Context, id: egui::Id, keeps: Keeps) -> f32 {
    let pass = ctx.cumulative_pass_nr();
    let g = ctx.data(|d| d.get_temp::<Gutter>(id)).unwrap_or_default();
    match (g.pass == pass, keeps) {
        (true, _) => g.last,
        (false, Keeps::Widest) => g.last.max(g.widest),
        (false, Keeps::LastPass) => g.widest,
    }
}

/// Note a label `width` wide (margins in) drawn in gutter `id`; a pass
/// whose widest outgrows the gutter it was drawn at draws the window
/// again, so every plot takes it at once.
pub fn note_gutter_width(ctx: &egui::Context, id: egui::Id, keeps: Keeps, width: f32) {
    let pass = ctx.cumulative_pass_nr();
    let grew = ctx.data_mut(|d| {
        let g = d.get_temp_mut_or_default::<Gutter>(id);
        if g.pass != pass {
            let last = match keeps {
                Keeps::Widest => g.last.max(g.widest),
                Keeps::LastPass => g.widest,
            };
            *g = Gutter {
                pass,
                widest: 0.0,
                last,
            };
        }
        g.widest = g.widest.max(width);
        g.widest > g.last + 0.5
    });
    if grew {
        ctx.request_repaint();
    }
}

/// How wide egui_plot draws value label `text` in `font`: the text and
/// its 4 pt either side.
pub fn value_label_width(ctx: &egui::Context, font: &egui::FontId, text: &str) -> f32 {
    let w = ctx.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    });
    w + 8.0
}

/// Note where the Paper Strip's plot runs while it lies across, `x` its
/// left and right (left of its overlays' scales), so a chart under it
/// ends there too and their times line up (Hugh, #1252).
pub fn note_time_span(ctx: &egui::Context, x: egui::Rangef) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("time span"), (pass, x)));
}

/// The width a time chart whose gutter starts at `left` takes to end
/// where the strip's plot does: only one under the strip, starting where
/// it does, and only while the strip lies across.
pub fn time_width(ctx: &egui::Context, left: f32) -> Option<f32> {
    let pass = ctx.cumulative_pass_nr();
    let (at, x) = ctx.data(|d| d.get_temp::<(u64, egui::Rangef)>(egui::Id::new("time span")))?;
    let under = pass <= at + 1 && (left + time_gutter(ctx) - x.min).abs() < 2.0;
    under.then_some(x.max - left)
}

fn gutter_id() -> egui::Id {
    egui::Id::new("time gutter")
}

/// The least the time panes' gutter is, points: "Early" and "Late"
/// beside the strip lying across, with room to spare.
pub const GUTTER_MIN: f32 = 46.0;
/// Room left of a value label in the gutter, points.
const GUTTER_PAD: f32 = 10.0;

/// The time panes' shared left gutter: as wide as the widest value label
/// any of them has drawn, padded, instead of a fixed 76 pt (#1225, Peter's
/// pick with Hugh). It only grows, so a pan or zoom whose labels are
/// narrower doesn't shift the time axes under the pointer.
pub fn time_gutter(ctx: &egui::Context) -> f32 {
    (gutter_width(ctx, gutter_id(), Keeps::Widest) + GUTTER_PAD).max(GUTTER_MIN)
}

/// The time panes' gutter fits the labels drawn from now on only: for a
/// take started or opened (Hugh on #1239).
pub fn reset_time_gutter(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Gutter>(gutter_id()));
}

/// Note a value label drawn in the time panes' gutter, `rect` where it
/// was drawn; a label wider than the gutter drawn draws the window again.
pub fn note_gutter_label(ctx: &egui::Context, rect: egui::Rect) {
    note_gutter_width(ctx, gutter_id(), Keeps::Widest, rect.width());
}

fn note_drawn(ui: &Ui, title: &str, key: &str, rect: egui::Rect) {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.ctx().data_mut(|d| {
        let e = d.get_temp_mut_or_default::<(u64, Vec<(String, egui::Rect)>)>(egui::Id::new(
            "tools drawn",
        ));
        if e.0 != pass {
            *e = (pass, Vec::new());
        }
        e.1.push((format!("{title}/{key}"), rect));
    });
}

/// Space between a toolbar's controls.
const BAR_GAP: f32 = 8.0;
/// The "…" button's width, kept free when anything folds.
const MORE_W: f32 = 30.0;

/// The keys of `order` that fold so the rest, with "…", fit in `room`:
/// the last ones first, as a Mac toolbar folds from its right, never
/// those in `keep`. A gap left at the end folds with what follows it.
fn fold(order: &[(String, f32)], keep: &[String], room: f32) -> Vec<String> {
    let kept = |k: &str| keep.iter().any(|c| c == k);
    // The row with the first `n` controls and every kept one after them.
    let shown = |n: usize| -> Vec<&(String, f32)> {
        order
            .iter()
            .enumerate()
            .filter(|&(i, (k, _))| i < n || kept(k))
            .map(|(_, c)| c)
            .collect()
    };
    let width = |n: usize| {
        let row = shown(n);
        row.iter().map(|(_, w)| w).sum::<f32>() + BAR_GAP * row.len().saturating_sub(1) as f32
    };
    if width(order.len()) <= room {
        return Vec::new();
    }
    let mut n = order.len();
    while n > 0 && width(n) + BAR_GAP + MORE_W > room {
        n -= 1;
    }
    while n > 0 && order[n - 1].0.starts_with('|') {
        n -= 1;
    }
    order[n..]
        .iter()
        .filter(|(k, _)| !kept(k))
        .map(|(k, _)| k.clone())
        .collect()
}

/// The next control in a pane's toolbar never folds into "…": the
/// pane's main action, such as New Watch… or Start Test.
pub fn keep_next(ui: &Ui) {
    if let Some(mut b) = bar(ui).filter(|b| b.depth == 0) {
        b.keep_next = true;
        set_bar(ui, Some(b));
    }
}

fn keep_id(title: &str) -> egui::Id {
    egui::Id::new(("pane toolbar keeps", title))
}

fn key_id(title: &str) -> egui::Id {
    egui::Id::new(("pane toolbar key", title))
}

/// Note a toolbar icon and its name for the toolbar's key, once, while
/// the row is drawn.
pub fn note_icon(ui: &Ui, icon: Icon, name: &str) {
    if let Some(mut b) = bar(ui).filter(|b| b.depth == 0 && b.menu.is_none()) {
        if !b.icons.iter().any(|(_, n)| n == name) {
            b.icons.push((icon, name.to_string()));
            set_bar(ui, Some(b));
        }
    }
}

/// A pane's toolbar: its controls in one row, its "?" at the right. What
/// doesn't fit folds into a "…" menu at the row's end, with words, and
/// comes back out when the pane is wide enough again; a pane's plot never
/// gives up room for its tools.
pub fn pane_toolbar(ui: &mut Ui, title: &str, help_text: &[&str], controls: impl FnMut(&mut Ui)) {
    pane_toolbar_full(ui, title, help_text, None, controls);
}

/// [`pane_toolbar`] with the pane's Info toggle ("i") pinned just left of
/// the "?", `hint` its hover: `info` flips when it is clicked.
pub fn pane_toolbar_info(
    ui: &mut Ui,
    title: &str,
    help_text: &[&str],
    (info, hint): (&mut bool, &str),
    controls: impl FnMut(&mut Ui),
) {
    let mut on = *info;
    let mut pin = |ui: &mut Ui| {
        let accent = pal(ui).accent;
        if icon_toggle(ui, Icon::Info, on, accent)
            .on_hover_text(hint)
            .clicked()
        {
            on = !on;
        }
    };
    pane_toolbar_pinned(ui, title, help_text, Some(&mut pin), controls);
    *info = on;
}

/// [`pane_toolbar`] with one control `pinned` just left of the "?": it
/// never folds and never moves, however the row's controls fold. Gives
/// the row's room left over between its last control and `pinned`
/// ([`pane_toolbar_full`]).
pub fn pane_toolbar_pinned(
    ui: &mut Ui,
    title: &str,
    help_text: &[&str],
    pinned: Option<&mut dyn FnMut(&mut Ui)>,
    controls: impl FnMut(&mut Ui),
) -> egui::Rect {
    pane_toolbar_full(ui, title, help_text, pinned, controls)
}

/// A pane's toolbar: its controls, then at its right end its `pinned`
/// control and the "?". Gives the room the row leaves over, from its last
/// control to [`SPARE_CLEAR`] short of `pinned` (or of the "?"), for a
/// pane's passing note that is no control and never folds one (#2790).
fn pane_toolbar_full(
    ui: &mut Ui,
    title: &str,
    help_text: &[&str],
    pinned: Option<&mut dyn FnMut(&mut Ui)>,
    mut controls: impl FnMut(&mut Ui),
) -> egui::Rect {
    let full = ui.available_rect_before_wrap();
    let q = egui::Rect::from_min_size(
        egui::pos2(full.right() - 18.0, full.top() + 4.0),
        Vec2::splat(16.0),
    );
    let pin_w = if pinned.is_some() {
        CONTROL_H + 6.0
    } else {
        0.0
    };
    if let Some(pin) = pinned {
        let r = egui::Rect::from_min_size(
            egui::pos2(full.right() - 26.0 - CONTROL_H - 2.0, full.top() + 1.0),
            Vec2::new(CONTROL_H, CONTROL_H),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| pin(ui));
    }
    let mut text = help_text.to_vec();
    text.extend_from_slice(crate::help::TOOLBAR);
    // The key from the row as last drawn.
    let key: Vec<(Icon, String)> = ui
        .ctx()
        .data(|d| d.get_temp(key_id(title)))
        .unwrap_or_default();
    ui.scope_builder(egui::UiBuilder::new().max_rect(q), |ui| {
        help_with_key(ui, title, &text, &key)
    });
    let room = full.with_max_x(full.right() - 26.0 - pin_w);
    // Last frame's controls and their widths decide what folds now.
    let known: Vec<(String, f32)> = ui
        .ctx()
        .data(|d| d.get_temp(widths_id(title)))
        .unwrap_or_default();
    let keep: Vec<String> = ui
        .ctx()
        .data(|d| d.get_temp(keep_id(title)))
        .unwrap_or_default();
    let folded = fold(&known, &keep, room.width());
    let mut kept = Vec::new();
    let mut icons = Vec::new();
    let outer = bar(ui);
    let mut widths: Vec<(String, f32)> = Vec::new();
    let mut end = room.left();
    ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
        ui.set_clip_rect(room.intersect(ui.clip_rect()));
        ui.horizontal(|ui| {
            // The row as tall as its tallest field from the start, so each
            // control is centred on the same line.
            ui.set_min_height(CONTROL_H);
            ui.spacing_mut().item_spacing = Vec2::new(BAR_GAP, 4.0);
            set_bar(
                ui,
                Some(Bar {
                    title: title.to_string(),
                    folded: folded.clone(),
                    ..Default::default()
                }),
            );
            controls(ui);
            let row = bar(ui).unwrap_or_default();
            kept = row.keep.clone();
            icons = row.icons.clone();
            widths = control_widths(ui, title, &row.met, &known);
            if !folded.is_empty() {
                more_menu(ui, title, &folded, &mut controls);
            }
            set_bar(ui, outer.clone());
            end = ui.min_rect().right();
        });
    });
    ui.ctx().data_mut(|d| {
        d.insert_temp(widths_id(title), widths);
        d.insert_temp(keep_id(title), kept);
        d.insert_temp(key_id(title), icons);
    });
    let right = room.right() + 4.0 - SPARE_CLEAR;
    egui::Rect::from_min_max(
        egui::pos2((end + BAR_GAP).min(right), full.top()),
        egui::pos2(right, full.top() + CONTROL_H),
    )
}

/// How far a toolbar's passing note keeps clear of the control pinned at
/// the row's right end (Hugh 101 on #2790).
pub const SPARE_CLEAR: f32 = 12.0;

/// Each of the controls `met` in a toolbar's row and its width: as drawn
/// now, or as last measured (`known`) while it is folded.
fn control_widths(
    ui: &Ui,
    title: &str,
    met: &[String],
    known: &[(String, f32)],
) -> Vec<(String, f32)> {
    let drawn: Vec<(String, f32)> = ui
        .ctx()
        .data(|d| d.get_temp(egui::Id::new(("pane toolbar drawn", title))))
        .unwrap_or_default();
    let mut widths = Vec::new();
    for k in met {
        let w = drawn
            .iter()
            .chain(known.iter())
            .find(|(d, _)| d == k)
            .map_or(26.0, |(_, w)| *w);
        widths.push((k.clone(), w));
    }
    ui.ctx()
        .data_mut(|d| d.remove::<Vec<(String, f32)>>(egui::Id::new(("pane toolbar drawn", title))));
    widths
}

/// The "…" that holds a toolbar's `folded` controls.
fn more_menu(ui: &mut Ui, title: &str, folded: &[String], controls: &mut impl FnMut(&mut Ui)) {
    let more = ui
        .menu_button(RichText::new("…").size(14.0), |ui| {
            ui.set_min_width(280.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            set_bar(
                ui,
                Some(Bar {
                    title: title.to_string(),
                    menu: Some(()),
                    folded: folded.to_vec(),
                    ..Default::default()
                }),
            );
            controls(ui);
        })
        .response
        .on_hover_text("The settings the pane is too narrow to show here");
    note_drawn(ui, title, "…", more.rect);
}

/// One control of a pane's toolbar, named `key`: drawn in the row while
/// it fits, else under "…", where `add` sees it isn't in the toolbar and
/// draws its settings-list form, with words. Anywhere else (a settings
/// window) it is drawn as it is. `None` when not drawn here.
pub fn bar_item<R>(ui: &mut Ui, key: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let Some(mut b) = bar(ui).filter(|b| b.depth == 0) else {
        return Some(add(ui));
    };
    b.met.push(key.to_string());
    if std::mem::take(&mut b.keep_next) && b.menu.is_none() {
        b.keep.push(key.to_string());
    }
    let folded = b.folded.iter().any(|k| k == key);
    let show = folded == b.menu.is_some();
    b.depth = 1;
    set_bar(ui, Some(b.clone()));
    let out = if !show {
        None
    } else if b.menu.is_some() {
        Some(add(ui))
    } else {
        let inner = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            add(ui)
        });
        let w = inner.response.rect.width();
        let id = egui::Id::new(("pane toolbar drawn", b.title.as_str()));
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<(String, f32)>>(id)
                .push((key.to_string(), w));
        });
        note_drawn(ui, &b.title, key, inner.response.rect);
        Some(inner.inner)
    };
    b.depth = 0;
    set_bar(ui, Some(b));
    out
}

/// A thin line between groups of a toolbar's controls; folded with what
/// follows it.
pub fn bar_gap(ui: &mut Ui) {
    let n = bar(ui).map_or(0, |b| b.met.len());
    let key = format!("|{n}");
    // The first of the "…" menu's folded controls: no line above it, an
    // empty first row (Walter, #1718).
    let first = bar(ui).is_some_and(|b| b.menu.is_some() && b.folded.first() == Some(&key));
    bar_item(ui, &key, |ui| {
        if in_toolbar(ui) {
            // As tall as an icon, not the whole pane.
            let (rect, _) = ui.allocate_exact_size(Vec2::new(6.0, 18.0), Sense::hover());
            ui.painter().vline(
                rect.center().x,
                rect.y_range(),
                Stroke::new(1.0_f32, pal(ui).separator),
            );
        } else if !first {
            ui.separator();
        }
    });
}

/// The words a toolbar icon shows on hover: its name, then what it does.
fn hover(label: &str, hint: &str) -> String {
    if hint.is_empty() {
        label.to_string()
    } else {
        format!("{label}: {hint}")
    }
}

/// The compact menu arrow beside a toolbar icon (Position Brush or Save
/// Results), drawn the same way in either control.
pub fn small_menu_arrow(ui: &Ui, rect: egui::Rect) {
    let p = pal(ui);
    let c = egui::Pos2::new(rect.right() - 9.0, rect.center().y + 1.0);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            c + Vec2::new(-3.5, -1.75),
            c + Vec2::new(3.5, -1.75),
            c + Vec2::new(0.0, 1.75),
        ],
        if ui.is_enabled() {
            p.text
        } else {
            p.text_tertiary
        },
        Stroke::NONE,
    ));
}

/// A switch in a toolbar: its icon, tinted in `color` while on; with
/// words under "…" or in a settings list. True when flipped.
pub fn tool_switch(
    ui: &mut Ui,
    icon: Icon,
    color: Color32,
    label: &str,
    on: &mut bool,
    hint: &str,
) -> bool {
    tool_switch_unless(ui, icon, color, label, on, hint, None)
}

/// A [`tool_switch`] that can't be used now when `disabled` says why:
/// greyed, with that reason in its hover.
pub fn tool_switch_unless(
    ui: &mut Ui,
    icon: Icon,
    color: Color32,
    label: &str,
    on: &mut bool,
    hint: &str,
    disabled: Option<&str>,
) -> bool {
    note_icon(ui, icon, label);
    bar_item(ui, label, |ui| {
        ui.add_enabled_ui(disabled.is_none(), |ui| {
            if in_toolbar(ui) {
                let r = icon_toggle(ui, icon, *on, color)
                    .on_hover_text(hover(label, hint))
                    .on_disabled_hover_text(hover(label, disabled.unwrap_or("")));
                if r.clicked() {
                    *on = !*on;
                }
                r.clicked()
            } else {
                switch_row(ui, label, on, disabled.unwrap_or(hint))
            }
        })
        .inner
    })
    .unwrap_or(false)
}

/// A button in a toolbar: its icon, or its words under "…". `disabled`
/// says why it can't be used now, when it can't.
pub fn tool_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    hint: &str,
    disabled: Option<&str>,
) -> bool {
    note_icon(ui, icon, label);
    bar_item(ui, label, |ui| {
        let r = ui
            .add_enabled_ui(disabled.is_none(), |ui| {
                if in_toolbar(ui) {
                    icon_tool(ui, icon)
                } else {
                    ui.button(label)
                }
            })
            .inner;
        r.on_hover_text(hover(label, hint))
            .on_disabled_hover_text(hover(label, disabled.unwrap_or("")))
            .clicked()
    })
    .unwrap_or(false)
}

/// A button that keeps its words beside its icon in a toolbar, such as
/// Start Test: filled in the accent colour when `primary`.
pub fn tool_word_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    hint: &str,
    primary: bool,
    disabled: Option<&str>,
) -> bool {
    note_icon(ui, icon, label);
    word_button(ui, Some(icon), label, (hint, primary, disabled))
}

/// [`tool_word_button`] with its words alone, for a button no icon in the
/// app means, such as the Dynamic Poise pane's Record Trial… (Hugh 129 on
/// #2967): never one borrowed from a button that does something else.
pub fn tool_words_button(ui: &mut Ui, label: &str, hint: &str, disabled: Option<&str>) -> bool {
    word_button(ui, None, label, (hint, false, disabled))
}

/// A toolbar button of words, after its `icon` where it has one.
fn word_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    (hint, primary, disabled): (&str, bool, Option<&str>),
) -> bool {
    bar_item(ui, label, |ui| {
        let p = pal(ui);
        let r = ui
            .add_enabled_ui(disabled.is_none(), |ui| {
                let enabled = ui.is_enabled();
                let ink = if primary && enabled {
                    p.on_accent
                } else if enabled {
                    p.text
                } else {
                    p.text_tertiary
                };
                let size = if in_toolbar(ui) { 12.5 } else { 13.0 };
                let font = if primary {
                    semibold(size)
                } else {
                    FontId::proportional(size)
                };
                let galley = ui.painter().layout_no_wrap(label.to_string(), font, ink);
                // The icon and the gap after it, where there is one.
                let icon_w = if icon.is_some() { 14.0 + 5.0 } else { 0.0 };
                let pad = Vec2::new(8.0, 3.0);
                let size = Vec2::new(
                    pad.x * 2.0 + icon_w + galley.size().x,
                    (galley.size().y + pad.y * 2.0).max(24.0),
                );
                let sense = if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let (rect, resp) = ui.allocate_exact_size(size, sense);
                let fill = if primary && enabled {
                    p.accent
                } else if resp.hovered() && enabled {
                    p.control_hover
                } else {
                    p.control
                };
                let radius = CornerRadius::same(CONTROL_RADIUS);
                ui.painter().rect_filled(rect, radius, fill);
                if let Some(icon) = icon {
                    let ir = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + pad.x + 7.0, rect.center().y),
                        Vec2::splat(14.0),
                    );
                    crate::icons::draw(ui.painter(), ir, icon, ink);
                }
                ui.painter().galley(
                    egui::pos2(
                        rect.left() + pad.x + icon_w,
                        rect.center().y - galley.size().y / 2.0,
                    ),
                    galley,
                    ink,
                );
                resp
            })
            .inner;
        r.on_hover_text(hint)
            .on_disabled_hover_text(disabled.unwrap_or(""))
            .clicked()
    })
    .unwrap_or(false)
}

/// A toolbar control that holds a value, such as a field or a menu: its
/// name in words, the control after it; with its name under "…" or in a
/// settings list. Icons are kept for what can be clicked, so a name that
/// only labels a control stays a word.
pub fn tool_field<R>(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    control: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    bar_item(ui, label, |ui| {
        if in_toolbar(ui) {
            let p = pal(ui);
            ui.add(
                egui::Label::new(RichText::new(label).small().color(p.text_secondary))
                    .selectable(false),
            )
            .on_hover_text(hover(label, hint));
            control(ui)
        } else {
            row(ui, label, Some(hint), control)
        }
    })
}

/// Whether the pointer is on `rect` of `layer` with nothing over it there,
/// as a tucked pane that is out is over the others. A tooltip doesn't
/// count: the one `rect` shows may reach the pointer.
pub fn pointer_on(ctx: &egui::Context, layer: egui::LayerId, rect: egui::Rect) -> bool {
    let Some(p) = ctx.pointer_hover_pos().filter(|p| rect.contains(*p)) else {
        return false;
    };
    ctx.memory(|m| {
        m.layer_ids()
            .filter(|l| l.order != egui::Order::Tooltip && m.areas().is_visible(l))
            .filter(|l| m.area_rect(l.id).is_some_and(|r| r.contains(p)))
            .last()
            .is_none_or(|top| top == layer)
    })
}

/// A search box in a toolbar: the magnifying glass every app puts beside
/// one, then the box; with its name under "…" or in a settings list.
pub fn tool_search<R>(ui: &mut Ui, hint: &str, control: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    note_icon(ui, Icon::Search, "Search");
    bar_item(ui, "Search", |ui| {
        if in_toolbar(ui) {
            let p = pal(ui);
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            crate::icons::draw(ui.painter(), rect, Icon::Search, p.text_secondary);
            resp.on_hover_text(hover("Search", hint));
            control(ui)
        } else {
            row(ui, "Search", Some(hint), control)
        }
    })
}

/// One of a few choices in a toolbar: a row of icons, the picked one
/// tinted; under "…" or in a settings list, the choices in words. True
/// when the choice changed. Two choices are one button, not two icons:
/// the icon of the choice in use, and a click changes to the other.
pub fn tool_choice<T: PartialEq + Copy>(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    value: &mut T,
    choices: &[(T, Icon, &str, &str)],
) -> bool {
    if let [(off, off_icon, off_name, off_why), (on, on_icon, on_name, on_why)] = *choices {
        note_icon(ui, off_icon, &format!("{label}: {off_name}"));
        note_icon(ui, on_icon, &format!("{label}: {on_name}"));
        return bar_item(ui, label, |ui| {
            if in_toolbar(ui) {
                // Two modes, not on and off: the icon is the mode in use,
                // and a click changes to the other.
                let now_on = *value == on;
                let (icon, name, why, other) = if now_on {
                    (on_icon, on_name, on_why, off_name)
                } else {
                    (off_icon, off_name, off_why, on_name)
                };
                let r = icon_tool(ui, icon)
                    .on_hover_text(format!("{label}: {}. Click for {other}.", hover(name, why)));
                if r.clicked() {
                    *value = if now_on { off } else { on };
                }
                r.clicked()
            } else {
                let words = [(off, off_name, off_why), (on, on_name, on_why)];
                row(ui, label, Some(hint), |ui| segmented(ui, value, &words))
            }
        })
        .unwrap_or(false);
    }
    for &(_, icon, name, _) in choices {
        note_icon(ui, icon, &format!("{label}: {name}"));
    }
    bar_item(ui, label, |ui| {
        if in_toolbar(ui) {
            let p = pal(ui);
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut changed = false;
            for &(v, icon, name, why) in choices {
                let picked = *value == v;
                let r = icon_toggle(ui, icon, picked, p.accent)
                    .on_hover_text(format!("{label}: {}", hover(name, why)));
                if r.clicked() && !picked {
                    *value = v;
                    changed = true;
                }
            }
            changed
        } else {
            let words: Vec<(T, &str, &str)> =
                choices.iter().map(|&(v, _, n, h)| (v, n, h)).collect();
            row(ui, label, Some(hint), |ui| segmented(ui, value, &words))
        }
    })
    .unwrap_or(false)
}

/// A square button with only an icon, for a toolbar: plain until hovered.
pub fn icon_tool(ui: &mut Ui, icon: Icon) -> Response {
    let p = pal(ui);
    let sense = if ui.is_enabled() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), sense);
    if resp.hovered() && ui.is_enabled() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(CONTROL_RADIUS), p.control_hover);
    }
    let ink = if ui.is_enabled() {
        p.text_secondary
    } else {
        p.text_tertiary.gamma_multiply(0.6)
    };
    crate::icons::draw(ui.painter(), rect.shrink(4.0), icon, ink);
    resp
}

/// A button that stays pressed while `on`: a switch in a toolbar. Its
/// response is marked changed when clicked.
pub fn toggle(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    let p = pal(ui);
    let text = RichText::new(label)
        .size(12.5)
        .color(if *on { p.text } else { p.text_secondary });
    // One line always: a narrow toolbar must not stack the label's letters.
    let mut resp = ui.add(
        egui::Button::new(text)
            .wrap_mode(egui::TextWrapMode::Extend)
            .selected(*on)
            .corner_radius(CornerRadius::same(CONTROL_RADIUS)),
    );
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp
}

/// The small pictures on the pane buttons at the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Watch,
    Readings,
    Strip,
    Profile,
    Scope,
    Steadiness,
    Periods,
    Cycle,
    Autocorrelation,
    Allan,
    Cusum,
    Fft,
    Stft,
    Wavelet,
    Reserve,
    /// A run of dominoes: the Test Plan pane (#3062).
    Plan,
    /// A page of writing: a watch report (#1866).
    Document,
    /// A shop's front: the shop a report is from.
    Shop,
    Microphone,
    Isochronism,
    Positions,
    Poise,
    Complication,
    /// The readings themselves: a hare, a swing and a seesaw, wherever
    /// the app shows or toggles one of them.
    Rate,
    Amplitude,
    BeatError,
    Charts,
    Distributions,
    Settings,
    Record,
    Plus,
    Cross,
    Stop,
    Save,
    /// Hear the microphone on headphones (#2236).
    Headphones,
    /// A pencil: this text is yours to change (#3258).
    Pencil,
    Export,
    Bucket,
    Wheel,
    Mesh,
    Copy,
    SaveTable,
    RateLine,
    Rails,
    Truing,
    AutoCentre,
    Masks,
    ArrowDown,
    ArrowRight,
    Stacked,
    Beside,
    Db,
    PalletFork,
    OneClock,
    TwoClocks,
    Notes,
    Drum,
    Stopwatch,
    /// A push pin: keep the readings' cards open.
    Pin,
    Gears,
    ProbLine,
    SCurve,
    TwoSeconds,
    BarrelIn,
    Barrel24,
    BarrelOut,
    Wave,
    Sheet,
    Search,
    WatchBox,
    NewWatch,
    Back,
    Funnel,
    Fit,
    Highlighter,
    Info,
    /// Isochronism's views: the curve, and the walk.
    IsoCurve,
    IsoWalk,
    /// The Paper Strip's still paper.
    StillPaper,
    /// The Paper Strip's time of day.
    TimeOfDay,
    /// A station's icon (#3225, #3258, Hugh 205): a cradle mic, a mic
    /// stand with servos once one is paired.
    Cradle,
    ServoStand,
    /// The Stand pane's Details, over its drawing.
    OnDrawing,
    /// Leave outlying hours off the Power Reserve charts' scale (#4520).
    HideOutliers,
    Temperature,
    /// The Notes pane (#4832).
    TakeNotes,
}

/// What an alert says about itself: a warning (a triangle in the text
/// colour) or a failure (Bad's red, on the icon only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alert {
    Warning,
    Bad,
}

/// An alert's icon in `rect`: the words beside it stay in text colour.
pub fn alert_icon(painter: &egui::Painter, rect: egui::Rect, kind: Alert, p: &Palette) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0;
    let (ink, mark) = match kind {
        Alert::Warning => {
            let top = c + Vec2::new(0.0, -r * 0.95);
            let left = c + Vec2::new(-r, r * 0.8);
            let right = c + Vec2::new(r, r * 0.8);
            painter.add(egui::Shape::closed_line(
                vec![top, right, left],
                Stroke::new(1.3_f32, p.text),
            ));
            (p.text, c + Vec2::new(0.0, r * 0.12))
        }
        Alert::Bad => {
            painter.circle_filled(c, r, p.bad);
            (p.on_accent, c)
        }
    };
    let stem = r * 0.36;
    painter.line_segment(
        [
            mark + Vec2::new(0.0, -stem),
            mark + Vec2::new(0.0, stem * 0.45),
        ],
        Stroke::new(1.4_f32, ink),
    );
    painter.circle_filled(mark + Vec2::new(0.0, stem * 1.05), 0.85, ink);
}

/// An alert's icon, then its words in the text colour (`secondary` for a
/// caption).
pub fn alert_label(ui: &mut Ui, kind: Alert, words: &str, small: bool) -> Response {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let size = if small { 12.0 } else { 14.0 };
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        alert_icon(ui.painter(), rect, kind, p);
        let text = RichText::new(words).color(if small { p.text_secondary } else { p.text });
        ui.add(egui::Label::new(if small { text.small() } else { text }).wrap());
    })
    .response
}

/// Diagonal hatching across `rect` (lines at 45°, `pitch` apart): how a
/// masked stretch is drawn, so it can't be taken for a faint one.
pub fn hatch(painter: &egui::Painter, rect: egui::Rect, color: Color32, width: f32, pitch: f32) {
    if !rect.is_positive() {
        return;
    }
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let h = rect.height();
    // Lines anchored to whole multiples of the pitch, so neighbouring
    // rects' hatching lines up.
    let mut x = ((rect.left() - h) / pitch).floor() * pitch;
    while x <= rect.right() {
        painter.line_segment(
            [egui::pos2(x, rect.bottom()), egui::pos2(x + h, rect.top())],
            Stroke::new(width, color),
        );
        x += pitch;
    }
}

/// A square button with an icon. While `on` it is a chip tinted in `color`
/// with the icon in full colour; while off the icon is a faint grey, so the
/// panes that show stand out at a glance.
pub fn icon_toggle(ui: &mut Ui, icon: Icon, on: bool, color: Color32) -> Response {
    let off = pal(ui).text_tertiary.gamma_multiply(0.75);
    icon_toggle_off(ui, icon, on, color, off)
}

/// [`icon_toggle`], with the icon in `off` while off: the pane buttons'
/// icons are the secondary text colour, and the accent while shown.
pub fn icon_toggle_off(
    ui: &mut Ui,
    icon: Icon,
    on: bool,
    color: Color32,
    off: Color32,
) -> Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let radius = CornerRadius::same(CONTROL_RADIUS);
    if on {
        ui.painter().rect(
            rect.shrink(0.5),
            radius,
            color.gamma_multiply(0.16),
            Stroke::new(1.0_f32, color.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, radius, p.control_hover);
    }
    let c = if on { color } else { off };
    crate::icons::draw(ui.painter(), rect.shrink(4.0), icon, c);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), on, "")
    });
    resp
}

/// A square button with an icon, `size` across, for a control on a card:
/// filled in `color` when `strong`, else a plain button. Picked, it is
/// tinted as a toggle that is on. Its corners are `radius`.
pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    radius: u8,
    color: Color32,
    strong: bool,
    picked: bool,
) -> Response {
    let p = pal(ui);
    let sense = if ui.is_enabled() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let radius = CornerRadius::same(radius);
    let enabled = ui.is_enabled();
    let (fill, ink) = if strong && enabled {
        (color, Color32::WHITE)
    } else if picked {
        (color.gamma_multiply(0.18), color)
    } else if resp.hovered() && enabled {
        (p.control_hover, p.text)
    } else {
        (p.control, if enabled { p.text } else { p.text_tertiary })
    };
    ui.painter().rect_filled(rect, radius, fill);
    if picked {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            radius,
            Stroke::new(1.0_f32, color.gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
    }
    crate::icons::draw(ui.painter(), rect.shrink(size * 0.2), icon, ink);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, picked, ""));
    resp
}

/// A searchable menu: a search field at its top over a list it filters,
/// kept as one behaviour for every such menu (docs/developer/design/design-guide.md,
/// "Search menus"):
/// - each open starts with an empty search and the caret in the field;
/// - a click in the field never closes the menu: its popup is built with
///   [`SEARCH_MENU_CLOSE`];
/// - ↑/↓ move a highlight over the list, from the first match, and Enter
///   picks the item highlighted ([`MenuSearch::item`]);
/// - a ⊗ at the field's right clears it once it has text;
/// - Backspace clears the text; a click outside closes the menu;
/// - Tab and Shift+Tab stay within the menu.
pub struct MenuSearch {
    id: egui::Id,
    /// The item lit, if any: none while the search is empty and the
    /// current item isn't listed, until ↑/↓ or Tab.
    highlight: Option<usize>,
    items: usize,
    moved: bool,
    /// The search was empty as the menu opened or was cleared: the
    /// highlight goes to the current item, so Enter keeps it.
    seek_current: bool,
    /// Enter, this frame: the item highlighted is picked.
    pub enter: bool,
}

/// How a searchable menu closes: a pick, a click
/// outside it, or its button again; never a click in its field. Plain
/// menus, with no field, close on any click.
pub const SEARCH_MENU_CLOSE: egui::PopupCloseBehavior =
    egui::PopupCloseBehavior::CloseOnClickOutside;

impl MenuSearch {
    /// The search field at the top of a searchable menu, `typed` its
    /// text, `hint` its placeholder and `hover` what it searches.
    pub fn field(ui: &mut Ui, typed: &mut String, hint: &str, hover: &str) -> MenuSearch {
        let id = ui.id().with("menu search");
        let pass = ui.ctx().cumulative_pass_nr();
        // Opened this frame: the menu wasn't drawn the frame before.
        let opened = ui
            .data(|d| d.get_temp::<u64>(id.with("drawn")))
            .is_none_or(|last| last + 1 < pass);
        ui.data_mut(|d| d.insert_temp(id.with("drawn"), pass));
        // Tab and Shift+Tab stay within the menu: focus never leaves its
        // layer for the window behind.
        let layer = ui.layer_id();
        ui.ctx().memory_mut(|m| m.set_modal_layer(layer));
        if opened {
            typed.clear();
        }
        let mut refocus = opened;
        let (down, up, enter) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                // Enter is the menu's alone: a dialog behind it never
                // takes it as its default button.
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        let mut highlight = if opened {
            None
        } else {
            ui.data(|d| d.get_temp::<Option<usize>>(id)).flatten()
        };
        if down {
            highlight = Some(highlight.map_or(0, |h| h + 1));
        }
        if up {
            highlight = Some(highlight.map_or(0, |h| h.saturating_sub(1)));
        }
        // The ⊗ at the right once there is text, the field filling the rest.
        let width = ui.available_width();
        let row = ui.allocate_ui_with_layout(
            Vec2::new(width, ui.spacing().interact_size.y),
            Layout::right_to_left(Align::Center),
            |ui| {
                let cleared = !typed.is_empty()
                    && ui
                        .add(egui::Button::new("⊗").frame_when_inactive(false))
                        .on_hover_text("Clear the search")
                        .clicked();
                let field = ui
                    .add(
                        egui::TextEdit::singleline(typed)
                            .id(id.with("field"))
                            .hint_text(hint)
                            .desired_width(ui.available_width()),
                    )
                    .on_hover_text(hover);
                (field, cleared)
            },
        );
        let (field, cleared) = row.inner;
        if cleared {
            typed.clear();
            refocus = true;
        }
        // A new search starts its highlight at the first match.
        if field.changed() || cleared {
            highlight = Some(0);
        }
        // The caret goes to the field, and stays asked for until it gets
        // there: on a dialog's press egui may hold the menu's layer under
        // the dialog for a frame, and a focus asked for then is lost.
        let want = id.with("want focus");
        if refocus {
            ui.data_mut(|d| d.insert_temp(want, true));
        }
        if ui.data(|d| d.get_temp::<bool>(want)).unwrap_or(false) {
            if field.has_focus() {
                ui.data_mut(|d| d.remove::<bool>(want));
            } else {
                field.request_focus();
            }
        }
        // With the search empty, the current item is lit if it is listed,
        // and otherwise nothing, so Enter never picks what wasn't chosen.
        // A search emptied by Backspace counts as cleared.
        let emptied = field.changed() || cleared;
        let seek_current = typed.is_empty() && (opened || emptied || refocus) && !down && !up;
        if seek_current {
            highlight = None;
        }
        MenuSearch {
            id,
            highlight,
            items: 0,
            moved: down || up,
            seek_current,
            enter,
        }
    }

    /// One item of the list the field filters, `on` ticked: drawn
    /// highlighted when ↑/↓ have brought the highlight to it. True when it
    /// is picked, by a click or by Enter on it; the menu then closes.
    pub fn item(&mut self, ui: &mut Ui, on: bool, words: impl Into<String>) -> (Response, bool) {
        let text = ticked(on, words);
        // With nothing typed, the highlight starts on the current item.
        if self.seek_current && on {
            self.highlight = Some(self.items);
            self.seek_current = false;
        }
        let lit = self.highlight == Some(self.items);
        let r = ui.add(egui::Button::selectable(lit, text).frame_when_inactive(lit));
        // Tab moves the one highlight too, so focus is never unseen.
        if r.gained_focus() && !lit {
            self.highlight = Some(self.items);
            ui.ctx().request_repaint();
        }
        self.items += 1;
        if lit && self.moved {
            r.scroll_to_me(None);
        }
        let picked = r.clicked() || (lit && self.enter);
        if picked {
            ui.close();
        }
        (r, picked)
    }

    /// The end of the list: the highlight is kept for the next frame,
    /// never past the last item.
    pub fn finish(self, ui: &Ui) {
        let highlight = self.highlight.map(|h| h.min(self.items.saturating_sub(1)));
        ui.data_mut(|d| d.insert_temp(self.id, highlight));
    }
}

/// Keep every open menu and pop-up above any dialog, and with none open,
/// the sheet opened last above the others. A click that lands in one frame
/// lifts both the sheet pressed and the question it opens, and egui then
/// keeps the order they had, which can leave the question behind (#3452,
/// #3485). egui lifts a dialog
/// to the top on each press inside it, so a menu that opens on that same
/// press, from a dialog shown a second time, can land behind it. Called
/// once a frame, after every dialog is drawn.
/// While a submenu marked with [`submenu_on_top`] is open, it goes up
/// instead: egui counts only a menu's root as an open pop-up, so lifting
/// the root would put it over its own submenus (#3259, Walter 245).
pub fn popups_above_dialogs(ctx: &egui::Context) {
    // egui keeps the layers lifted in one pass in the order they had, not
    // the order they are lifted in. So while a marked submenu is open
    // only the deepest lifts: it goes above its menu and every submenu
    // between, which each went up while it was the deepest. Lifting the
    // menu too would keep a submenu under it that was ever below it, as
    // when the menu opens again (Walter 245).
    let id = egui::Id::new(SUBMENUS_ON_TOP);
    let marked: Vec<egui::LayerId> = ctx.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
    if let Some(&deepest) = marked.last() {
        ctx.move_to_top(deepest);
        return;
    }
    let shown = ctx.memory(|m| m.areas().visible_layer_ids());
    for l in shown {
        if l.order == egui::Order::Foreground && egui::Popup::is_id_open(ctx, l.id) {
            ctx.move_to_top(l);
        }
    }
    let pass = ctx.cumulative_pass_nr();
    let open: Vec<(egui::LayerId, u64)> = ctx
        .data(|d| d.get_temp(egui::Id::new(SHEETS_OPEN)))
        .unwrap_or_default();
    let newest = open.iter().rev().find(|(_, last)| *last == pass);
    if let Some(&(l, _)) = newest.filter(|_| !egui::Popup::is_any_open(ctx)) {
        ctx.move_to_top(l);
    }
}

/// The ring round what has the keyboard: how wide, and the gap inside it,
/// which shows it round a button of its own colour.
const FOCUS_RING_W: f32 = 1.5;
const FOCUS_RING_GAP: f32 = 1.0;

/// Ring whatever has the keyboard, so Tab shows where it is and what Enter
/// will press (#4455). Called once a frame, after everything is drawn: the
/// one place that marks it, for egui's own controls and the app's alike. A
/// field typed in shows its cursor instead.
pub fn focus_ring(ctx: &egui::Context) {
    let Some(on) = ctx.memory(|m| m.focused()) else {
        return;
    };
    if !ctx.input(|i| i.focused) || egui::TextEdit::load_state(ctx, on).is_some() {
        return;
    }
    // Drawn this frame, and not scrolled out of view.
    let Some(w) = ctx.viewport(|v| v.this_pass.widgets.get(on).copied()) else {
        return;
    };
    if !w.interact_rect.is_positive() {
        return;
    }
    let window = ctx.content_rect();
    let out = FOCUS_RING_GAP + FOCUS_RING_W;
    // Whole at the window's edge; cut where what it is on is cut, as in a
    // list scrolled part way. A cut of less than a point is rounding.
    let ring = w.rect.expand(out).intersect(window);
    let seen = w.interact_rect;
    let side = |seen: f32, whole: f32, ring: f32| {
        if (seen - whole).abs() < 1.0 {
            ring
        } else {
            seen
        }
    };
    let clip = egui::Rect::from_min_max(
        egui::pos2(
            side(seen.left(), w.rect.left(), ring.left()),
            side(seen.top(), w.rect.top(), ring.top()),
        ),
        egui::pos2(
            side(seen.right(), w.rect.right(), ring.right()),
            side(seen.bottom(), w.rect.bottom(), ring.bottom()),
        ),
    );
    let accent = palette(ctx.style().visuals.dark_mode).accent;
    ctx.layer_painter(w.layer_id)
        .with_clip_rect(clip)
        .rect_stroke(
            ring,
            CornerRadius::same(CONTROL_RADIUS + 2),
            Stroke::new(FOCUS_RING_W, accent),
            egui::StrokeKind::Inside,
        );
}

/// The keys that press what has the keyboard, as egui has them.
pub const GO_KEYS: [egui::Key; 2] = [egui::Key::Space, egui::Key::Enter];

/// Give the keyboard back to a control that lost it by going out of use or
/// out of sight for a moment, once it is back: Listen while a stop is
/// taken in, or a toolbar left out of its pane's picture (#4485). Not once
/// the mouse or a key says where it goes next: any key, as it is lost, as
/// Return ends a field, and after that any but Space and Return, pressed
/// again for the control itself. Called once a frame, after everything is
/// drawn.
pub fn keep_focus(ctx: &egui::Context) {
    // What had the keyboard at the last frame's end, and what lost it.
    let kept = egui::Id::new("keep focus");
    let (was, lost) = ctx
        .data(|d| d.get_temp::<(Option<egui::Id>, Option<egui::Id>)>(kept))
        .unwrap_or_default();
    let on = ctx.memory(|m| m.focused());
    let moves = |e: &egui::Event| match e {
        egui::Event::Key {
            key,
            pressed: true,
            repeat: false,
            ..
        } => was.is_some() || !GO_KEYS.contains(key),
        egui::Event::PointerButton { .. } => true,
        _ => false,
    };
    let moved = on.is_some() || ctx.input(|i| i.events.iter().any(moves));
    let lost = was.or(lost).filter(|_| !moved);
    let back = lost
        .and_then(|id| ctx.viewport(|v| v.this_pass.widgets.get(id).copied()))
        .filter(|w| w.enabled && w.sense.is_focusable())
        .filter(|w| ctx.memory(|m| m.allows_interaction(w.layer_id)));
    if let Some(w) = back {
        ctx.memory_mut(|m| m.request_focus(w.id));
    }
    ctx.data_mut(|d| d.insert_temp(kept, (back.map_or(on, |w| Some(w.id)), lost)));
}

/// Bring what the keyboard has just moved to into view, wherever it is
/// scrolled out of it, so Space never works on a control nobody sees
/// (#4484). Called once a frame, before anything is drawn: the one place
/// that does it, for every scrolled page and list. What a click goes to
/// is under the pointer already, and stays there.
///
/// Asked for as a screen reader asks, which egui answers from inside
/// whatever the control is scrolled in.
pub fn focus_in_view(ctx: &egui::Context) {
    // What had the keyboard, and whether a key was the last thing used.
    let kept = egui::Id::new("focus in view");
    let (was, by_key) = ctx
        .data(|d| d.get_temp::<(Option<egui::Id>, bool)>(kept))
        .unwrap_or_default();
    let key = |e: &egui::Event| matches!(e, egui::Event::Key { pressed: true, .. });
    let keyed = ctx.input(|i| !i.pointer.any_pressed() && (by_key || i.events.iter().any(key)));
    let on = ctx.memory(|m| m.focused());
    ctx.data_mut(|d| d.insert_temp(kept, (on, keyed)));
    let Some(on) = on.filter(|_| by_key && on != was) else {
        return;
    };
    // Cut by less than a point is only rounding.
    let hidden = ctx.viewport(|v| {
        (v.prev_pass.widgets.get(on))
            .is_some_and(|w| !w.interact_rect.expand(1.0).contains_rect(w.rect))
    });
    if hidden {
        let ask = egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::ScrollIntoView,
            target: on.value().into(),
            data: None,
        };
        ctx.input_mut(|i| i.events.push(egui::Event::AccessKitActionRequest(ask)));
    }
}

/// Where the submenus [`popups_above_dialogs`] lifts last are kept for
/// the frame.
const SUBMENUS_ON_TOP: &str = "submenus on top";

/// Mark the submenu `ui` is in to stay above its menu once
/// [`popups_above_dialogs`] runs, called from inside it each frame. One
/// that opens to the left, where the window has no room on the right,
/// covers its menu instead of going under it. Deeper submenus mark
/// themselves after their parents, so the deepest is marked last.
pub fn submenu_on_top(ui: &Ui) {
    let layer = ui.layer_id();
    ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<egui::LayerId>>(egui::Id::new(SUBMENUS_ON_TOP))
            .push(layer);
    });
}

/// Narrower than this, a pane's Info panel ("i") opens over its plots.
pub const INFO_BESIDE_W: f32 = 600.0;
/// An Info panel's width, or a third of the pane if that is less.
pub const INFO_W: f32 = 300.0;

/// An Info panel of paragraphs under a `caption`, in [`info_scroll`]: the
/// first in the text's colour, the rest secondary, their words selectable.
pub fn info_text(ui: &mut Ui, id: egui::Id, (caption, lines): (&str, &[String]), max_h: f32) {
    let pal = pal(ui);
    info_scroll(ui, id, max_h, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.label(crate::theme::caption(caption).color(pal.text_secondary));
        for (i, l) in lines.iter().enumerate() {
            let colour = if i == 0 { pal.text } else { pal.text_secondary };
            ui.add(
                egui::Label::new(RichText::new(l).small().color(colour))
                    .wrap()
                    .selectable(true),
            );
        }
    });
}

/// A menu that lists every watch: `items` as tall as they are, or, in a
/// window too low for them all, scrolled inside it, with a bar at rest to
/// say there are more. It opens at its top each time, and scrolls to the
/// item the keyboard moves to.
pub fn long_menu<R>(ui: &mut Ui, items: impl FnOnce(&mut Ui) -> R) -> R {
    let margins = Frame::menu(ui.style()).total_margin().sum().y;
    let room = ui.ctx().content_rect().height() - margins;
    // egui keeps a menu to the size it first opened at; this lets it
    // grow, as when a watch is added or given a longer name.
    ui.set_max_height(room);
    let id = name_lacks(ui);
    let wider = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    ui.data_mut(|d| d.insert_temp(id, 0.0_f32));
    ui.set_max_width(ui.available_width() + wider);
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    // Each item on one line, the menu as wide as its longest and the bar:
    // a watch's name broke at its hyphen (#2129).
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    // Items stop at the menu's own edge: one cut there, reaching past it,
    // opened its submenu over the menu, having no room beside it.
    ui.visuals_mut().clip_rect_margin = 0.0;
    let id = ui.id().with("long menu");
    let area = scroll(egui::ScrollArea::vertical())
        .id_salt(id)
        .max_height(room);
    let shown = from_the_top(ui, id, area).show(ui, |ui| {
        arrows_in_order(ui);
        let inner = items(ui);
        follow_focus(ui, id.with("focus"));
        inner
    });
    shown.inner
}

/// A button of a menu, `words`, that opens a [`long_menu`] of `items`
/// beside it. egui tries each side with the list starting or ending at the
/// button; one too tall for both went under its own menu, even with a side
/// free (#4445). Such a list starts higher, as far as the window needs.
pub fn long_submenu(ui: &mut Ui, words: &str, items: impl FnOnce(&mut Ui)) -> Response {
    use egui::containers::menu::{is_in_menu, MenuState, SubMenu, SubMenuButton};
    let items = |ui: &mut Ui| long_menu(ui, items);
    if !is_in_menu(ui) {
        return ui.menu_button(words, items).response;
    }
    let id = SubMenu::id_from_widget_id(ui.next_auto_id());
    let SubMenuButton { button, sub_menu } = SubMenuButton::new(words);
    // Lit while its list is open, as egui's own.
    let widgets = ui.visuals().widgets.clone();
    if MenuState::from_ui(ui, |state, _| state.open_item == Some(id)) {
        ui.visuals_mut().widgets.inactive = widgets.open;
    }
    let response = ui.add(button);
    ui.visuals_mut().widgets = widgets;
    let mut beside = response.clone();
    if let Some(tall) = egui::AreaState::load(ui.ctx(), id).and_then(|a| a.size) {
        let window = ui.ctx().content_rect();
        // egui lines the list's first item up with the button.
        let above = Frame::menu(ui.style()).total_margin().sum().y / 2.0;
        let row = response.interact_rect.expand2(egui::vec2(0.0, above));
        if row.top() + tall.y > window.bottom() && row.bottom() - tall.y < window.top() {
            let up = row.top() + tall.y - window.bottom();
            beside.interact_rect = response.interact_rect.translate(egui::vec2(0.0, -up));
        }
    }
    sub_menu.show(ui, &beside, items);
    response
}

/// The widest a watch's name runs in a menu before it is cut short, points:
/// at 800 wide, a menu of them is narrow enough for one side of the menu it
/// opens from.
pub const MENU_NAME_W: f32 = 300.0;

/// Where a name in the menu `ui` is in leaves how much wider it needs the
/// menu to be, for [`long_menu`] to give it.
fn name_lacks(ui: &Ui) -> egui::Id {
    egui::Id::new("menu name lacks").with(ui.layer_id())
}

/// A watch's `name` as an item of a menu, drawn by `item`: a very long one
/// is cut short, and whole in its hover (#4434).
pub fn menu_name<'a>(
    ui: &mut Ui,
    name: &'a str,
    item: impl FnOnce(&mut Ui, egui::Atom<'a>) -> Response,
) -> Response {
    let item = item(ui, name.atom_max_width(MENU_NAME_W));
    let whole = item.intrinsic_size.map_or(0.0, |s| s.x);
    let cut = whole > item.rect.width();
    let widest = MENU_NAME_W + 2.0 * ui.spacing().button_padding.x;
    let lacks = (whole.min(widest) - item.rect.width()).ceil();
    let id = name_lacks(ui);
    // Only a [`long_menu`] gives it.
    let most = ui.data(|d| d.get_temp::<f32>(id));
    if let Some(most) = most.filter(|_| lacks > 0.0) {
        ui.data_mut(|d| d.insert_temp(id, most.max(lacks)));
        ui.ctx().request_discard("a menu's name needs more room");
    }
    match cut {
        true => item.on_hover_text(name),
        false => item,
    }
}

/// Whether a widget at `rect` is an item of the scrolled menu `ui`: not its
/// bar, nor the menu itself, which egui's Tab also stops at.
fn is_item(ui: &Ui, layer: egui::LayerId, rect: egui::Rect) -> bool {
    layer == ui.layer_id() && ui.max_rect().x_range().contains(rect.left())
}

/// The item of the scrolled menu `ui` that the keyboard is on.
fn focused_item(ui: &Ui) -> Option<Response> {
    let on = ui.memory(|m| m.focused())?;
    let item = ui.ctx().read_response(on)?;
    is_item(ui, item.layer_id, item.rect).then_some(item)
}

/// From an item of the scrolled menu `ui`, ↑ and ↓ go to the next one
/// above and below, and stop at the ends. Left to egui they go to whatever
/// is nearest, which can be a button behind the menu. Called before the
/// items are drawn.
fn arrows_in_order(ui: &Ui) {
    let pressed = |k| ui.input(|i| i.key_pressed(k));
    let up = pressed(egui::Key::ArrowUp);
    if !up && !pressed(egui::Key::ArrowDown) {
        return;
    }
    let Some(on) = focused_item(ui).map(|r| r.rect) else {
        return;
    };
    let next = ui.ctx().viewport(|v| {
        (v.prev_pass.widgets.get_layer(ui.layer_id()))
            .filter(|w| w.enabled && w.sense.is_focusable() && is_item(ui, w.layer_id, w.rect))
            .map(|w| (w.rect.top() - on.top(), w.id))
            .filter(|(by, _)| if up { *by < 0.0 } else { *by > 0.0 })
            .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
    });
    ui.memory_mut(|m| {
        m.move_focus(egui::FocusDirection::None);
        if let Some((_, id)) = next {
            m.request_focus(id);
        }
    });
}

/// Scroll the menu `ui` to the item the keyboard has just moved to.
/// `id` keeps the last it was on: egui's `gained_focus` misses a move by
/// its own arrow keys. At once, not eased, so a held key never runs ahead
/// of the list.
fn follow_focus(ui: &Ui, id: egui::Id) {
    let item = focused_item(ui);
    let on = item.as_ref().map(|r| r.id);
    let was = ui.data_mut(|d| {
        let was = d.get_temp::<Option<egui::Id>>(id).flatten();
        d.insert_temp(id, on);
        was
    });
    if let Some(r) = item.filter(|_| on != was) {
        r.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
    }
}

/// `area`, kept as `id`, at its top again whenever it was not drawn the
/// pass before.
fn from_the_top(ui: &Ui, id: egui::Id, area: egui::ScrollArea) -> egui::ScrollArea {
    let pass = ui.ctx().cumulative_pass_nr();
    let last = ui.ctx().data_mut(|d| {
        let last = d.get_temp::<u64>(id);
        d.insert_temp(id, pass);
        last
    });
    match last {
        Some(l) if l + 1 >= pass => area,
        _ => area.vertical_scroll_offset(0.0),
    }
}

/// An Info panel's scrolling body, `id` its own: no taller than `max_h`,
/// the room on screen, its bar always showing so what is below the edge
/// is not missed, and opening at its top again whenever it was not drawn
/// the pass before.
pub fn info_scroll(ui: &mut Ui, id: egui::Id, max_h: f32, body: impl FnOnce(&mut Ui)) {
    let area = scroll(egui::ScrollArea::vertical())
        .id_salt(id)
        .max_height(max_h)
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
    from_the_top(ui, id, area).show(ui, body);
}

/// Where an open Info panel drawn over a pane's body starts, in a pane
/// `full` too narrow for it beside the body ([`INFO_BESIDE_W`]): its
/// left edge. None while Info is shut or beside the body. Text the body
/// draws to be read, such as a readout, stops there (#1580).
pub fn info_over_left(full: egui::Rect, open: bool) -> Option<f32> {
    (open && full.width() < INFO_BESIDE_W).then(|| full.right() - info_over_w(full) - 4.0)
}

/// How wide Info is over a pane's body: [`INFO_W`], or less in a narrow
/// pane.
fn info_over_w(full: egui::Rect) -> f32 {
    INFO_W.min(full.width() - 16.0).max(120.0)
}

/// A pane's body with its Info panel ("i") when `open`: at the right,
/// [`INFO_W`] or a third of the pane wide, past a rule, in a pane at
/// least [`INFO_BESIDE_W`] wide; over the body from the pane's top right
/// corner in a narrower one. `panel` draws the panel's words no taller
/// than the height it is given, the part of the pane on screen; `id`
/// keeps the panel over the body apart from another pane's.
pub fn with_info(
    ui: &mut Ui,
    open: bool,
    id: egui::Id,
    panel: impl FnOnce(&mut Ui, f32),
    body: impl FnOnce(&mut Ui),
) {
    let pal = pal(ui);
    let full = ui.available_rect_before_wrap();
    if open && full.width() >= INFO_BESIDE_W {
        let w = INFO_W.min(full.width() / 3.0);
        let gap = 12.0;
        let plots = full.with_max_x(full.right() - w - gap);
        // Only the part of the pane on screen, so the panel scrolls rather
        // than running off the bottom.
        let side = full.with_min_x(full.right() - w).intersect(ui.clip_rect());
        ui.painter().vline(
            side.left() - gap / 2.0,
            side.y_range(),
            egui::Stroke::new(1.0_f32, pal.separator),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
            panel(ui, side.height());
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(plots), body);
        ui.allocate_rect(full, Sense::hover());
        return;
    }
    body(ui);
    if let Some(left) = info_over_left(full, open) {
        // Over the plots, from the pane's top right corner.
        let w = info_over_w(full);
        let seen = full.intersect(ui.clip_rect());
        egui::Area::new(id.with("info over"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(left, seen.top() + 4.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(w - 16.0);
                    let h = (seen.height() - 24.0).max(80.0);
                    ui.set_max_height(h);
                    panel(ui, h);
                });
            });
    }
}
