//! The bench tab row (#1862, M8): Watches, then one tab per bench in tab
//! order, then "+". It takes the place of the Bench | Watches switch.
//!
//! - A bench's tab is named for its station; a dot in the live colour
//!   marks a bench listening or playing a recording.
//! - Every station always has its tab (#3259): one is added for each
//!   station that has none, at launch and when a station is added
//!   ([`TimegrapherApp::station_tabs_settled`]). A station's tab has no ×;
//!   Remove Station in Settings › Stations closes it, asking first where
//!   the tab is recording or holds sound not saved
//!   ([`Confirm::CloseBench`]).
//! - "+" lists, a separator between each group: the microphones no
//!   station has, each adding a station on it; Open a Take ›, every
//!   watch's latest takes; and Open a Take From a Folder….
//! - A take opened, from "+", Watches, the File menu, a drop on the window
//!   or the command line, opens in a tab of its own (M8b, #4685): a bench
//!   that shows the take and belongs to no station
//!   ([`bench::Bench::take_only`]). It is named for the take's watch, with
//!   the date where another take of that watch is open, or for the take
//!   where it has no watch ([`watch_tab_name`], #4758); a ring in the ×'s
//!   room shows how far it has opened; it never listens, and its × closes
//!   it.

use super::*;
use eframe::egui::AtomExt as _;

/// A bench tab's room beside its name for the ×, kept whether the × shows
/// or not, so hovering a tab moves nothing.
const CLOSE_W: f32 = 14.0;
/// Half the ×'s width.
const CLOSE_ARM: f32 = 3.5;
/// The ×'s line width.
const CLOSE_STROKE: f32 = 1.3;
/// The live dot's radius, as [`theme::dot`] draws it.
const DOT_R: f32 = 3.5;
/// The room the live dot takes before a bench tab's name.
const DOT_W: f32 = 10.0;
/// A station's icon on its tab (#3225), and the room it takes with the
/// gap before the name.
const ICON: f32 = 14.0;
const ICON_W: f32 = 18.0;
/// A tab's padding either side of what it holds.
const TAB_PAD: f32 = 10.0;
/// How near the even share of a cut name is found, points.
const SHARE_STEP_W: f32 = 0.5;
/// Room the tab row leaves spare, against rounding and the frame's edge.
const ROW_SLACK: f32 = 12.0;
/// How far right of the ×'s middle the opening ring's is, clear of the name.
const RING_SHIFT: f32 = 3.0;
/// Between a watch's name and its take's date on a tab.
const DATED: &str = " · ";
/// The "+" button's hover while it holds tabs with no room on the row,
/// after their number.
const MORE_HINT: [&str; 2] = [
    "more station's tab is listed here first while the window is narrow.",
    "more stations' tabs are listed here first while the window is narrow.",
];

/// Which bench tabs the row draws, and what each reads.
struct TabFit {
    /// The tabs drawn on the row, in tab order, each with its name as
    /// drawn: whole, or cut ([`cut_name`]).
    drawn: Vec<(usize, String)>,
    /// The tabs listed first in "+", in tab order.
    folded: Vec<usize>,
}
/// Where the room the top row takes after the tab row, less the Stand
/// icon, is kept between frames.
const REST_ID: &str = "tab row rest";
/// Where the Stand icon's room on the bar is kept between frames.
const STAND_W_ID: &str = "stand icon room";
/// The Stand icon's room on the bar before it is first drawn: an icon
/// and the space after it.
const STAND_W: f32 = 28.0;
/// Where this frame's [`TimegrapherApp::stand_on_bar`] is kept.
const STAND_ON_ID: &str = "stand icon on the bar";
/// Where this frame's [`TimegrapherApp::notes_on_bar`] is kept.
const NOTES_ON_ID: &str = "notes icon on the bar";
/// The "+" button's hover.
pub(super) const PLUS_HINT: &str =
    "Add a station on a free microphone, or open a take in a tab of its own.";
/// "+" with every microphone listed held by a station.
pub(super) const EVERY_MIC_HAS_A_STATION: &str = "Every microphone has a station";
/// "+" › Open a Take, its watches' menus, and Unsorted Takes'.
pub(super) const OPEN_A_TAKE: &str = "Open a Take";
pub(super) const UNSORTED_TAKES: &str = "Unsorted Takes";
/// A watch's menu under Open a Take: its latest takes, at most this many.
pub(super) const TAKES_LISTED: usize = 10;
/// Beside a take being recorded, in a watch's menu.
pub(super) const RECORDING: &str = "Recording";
/// The last item of a watch's menu.
pub(super) const SHOW_ALL: &str = "Show All in Watches";
/// The hover of a watch with no takes, greyed.
pub(super) const NO_TAKES_YET: &str = "No takes yet";
/// Open a Take's hover, greyed with no Watches folder to list.
pub(super) const NO_WATCHES_FOLDER: &str = "There is no Watches folder";
/// "+" › Open a Take From a Folder…'s words and hover.
pub(super) const OPEN_TAKE: (&str, &str) = (
    "Open a Take From a Folder…",
    "Choose a saved take and open it in a tab of its own, beside the stations' tabs. That tab \
     doesn't listen.",
);
/// The ×'s hover.
pub(super) const CLOSE_HINT: &str =
    "Close this tab. It asks first while the station listens or holds sound not saved.";

/// What a press on the tab row asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TabPress {
    /// Show the Watches view.
    Watches,
    /// Show bench `i` (in tab order).
    Bench(usize),
    /// Close bench `i` (in tab order).
    Close(usize),
}

/// What a pick in the "+" menu does with a microphone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PlusPick {
    /// Station `i` has it: not listed.
    Held(usize),
    /// No station has it: add one on it and open its tab.
    New(String),
}

/// A pick in "+" › Open a Take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TakePick {
    /// A take, by its folder: opened in a tab of its own.
    Take(PathBuf),
    /// Show All in Watches on the watch of this id; Unsorted Takes' is
    /// empty.
    Watch(String),
}

/// The tab that said a message: its station, by number so a new name
/// follows, or a take's own tab ([`bench::Bench::take_tab`]), as two may
/// hold takes of one name, and what a tab is called changes (#4758).
#[derive(Clone, Debug, Default)]
pub(super) struct TabOf {
    pub(super) station: usize,
    pub(super) take_tab: u64,
    /// The take's [`own_name`], for once its tab is closed.
    pub(super) take: Option<String>,
}

/// The same tab, whatever its take is called by now.
impl PartialEq for TabOf {
    fn eq(&self, other: &Self) -> bool {
        (self.station, self.take_tab) == (other.station, other.take_tab)
            && self.take.is_some() == other.take.is_some()
    }
}

impl TimegrapherApp {
    /// The tab of `b`, for a message it says.
    pub(super) fn tab_of(&self, b: &bench::Bench) -> TabOf {
        TabOf {
            station: b.station,
            take_tab: b.take_tab,
            take: b.take_only.then(|| own_name(b)),
        }
    }

    /// The name `tab` goes by now.
    pub(super) fn name_of(&self, tab: &TabOf) -> String {
        let Some(take) = &tab.take else {
            return self.station_title(tab.station);
        };
        let mut tabs = self.benches().filter(|b| b.take_only);
        let of = tabs.find(|b| b.take_tab == tab.take_tab);
        of.map_or_else(|| take.clone(), |b| self.name_of_tab(b))
    }

    /// Bench `i` in tab order, the one on show among them.
    pub(super) fn bench_at(&self, i: usize) -> &bench::Bench {
        match i == self.shown_at {
            true => &self.bench,
            false => &self.hidden[self.hidden_index(i)],
        }
    }

    /// Bench `i`'s tab name: its station's name as shown; on a take's own
    /// tab, the take's watch ([`watch_tab_name`]), or with none the take's
    /// folder or file name; or the plan whose run is open there (#3437).
    pub(super) fn tab_name(&self, i: usize) -> String {
        self.name_of_tab(self.bench_at(i))
    }

    fn name_of_tab(&self, b: &bench::Bench) -> String {
        if !b.take_only {
            return self.station_title(b.station);
        }
        let own = own_name(b);
        let of = |b: &bench::Bench| {
            let a_take = b.take_only && b.test.run_down.is_none();
            self.named_watch_on(b).filter(|_| a_take)
        };
        let Some(watch) = of(b) else {
            return own;
        };
        // By the name shown, so two watches of one name don't read alike.
        let others: Vec<String> = (self.benches())
            .filter(|o| !std::ptr::eq(*o, b) && of(o).is_some_and(|w| w.0 == watch.0))
            .map(own_name)
            .collect();
        watch_tab_name(&watch.0, &own, &others)
    }

    /// Bench `i`'s tab hover: what it listens to, as the status line names
    /// it; or, not listening, its station's microphone, or where to pick one.
    /// A take's: which take, of which watch, or how far it has opened.
    pub(super) fn tab_hint(&self, i: usize) -> String {
        let b = self.bench_at(i);
        if b.take_only {
            let own = own_name(b);
            if b.test.run_down.is_some() {
                return format!("{own} is a run-down in a tab of its own. It doesn't listen.");
            }
            if let Some(read) = opening(b) {
                return read.tab_hint(&own);
            }
            let of = (self.named_watch_on(b))
                .map_or_else(|| "with no watch".to_string(), |w| format!("of {}", w.0));
            return format!("{own}, a take {of}. This tab doesn't listen.");
        }
        let station = self.station_title(b.station);
        if b.running() {
            return format!("{station} is listening to {}.", b.recording.source_label);
        }
        match self.mic_label(b.station) {
            m if m == stations::CHOOSE_MIC => {
                format!("{} Not listening.", stations::pick_mic_words(&station))
            }
            m if b
                .test
                .plan_run
                .as_ref()
                .is_some_and(|r| r.run.paused().is_some()) =>
            {
                format!("{station} on {m}. Its test plan is paused.")
            }
            m => format!("{station} on {m}. Not listening."),
        }
    }

    /// The tab row: Watches, a tab per bench and "+", in the top row where
    /// the Bench | Watches switch was. Tabs with no room on the row are
    /// listed first in "+", which then shows how many.
    pub(super) fn tab_row(&mut self, ui: &mut egui::Ui) {
        let mut press = None;
        let mut fit = None;
        egui::Frame::new()
            .fill(theme::pal(ui).control)
            .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS + 1))
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let on_watches = self.watches_view.view == View::Watches;
                    let (_, name, hint) = VIEWS[1];
                    if self
                        .plain_tab(ui, name, on_watches)
                        .on_hover_text(hint)
                        .clicked()
                    {
                        press = Some(TabPress::Watches);
                    }
                    let f = self.tab_fit(ui);
                    for (i, text) in &f.drawn {
                        let picked = !on_watches && *i == self.shown_at;
                        let closable = self.closable(*i);
                        if let Some(p) = self.bench_tab(ui, *i, text, picked, closable) {
                            press = Some(p);
                        }
                    }
                    fit = Some(f);
                });
            });
        let folded = fit.map(|f| f.folded).unwrap_or_default();
        let (label, hint) = match folded.len() {
            0 => ("+".to_string(), PLUS_HINT.to_string()),
            n => {
                let more = MORE_HINT[usize::from(n > 1)];
                (format!("+ {n}"), format!("{n} {more} {PLUS_HINT}"))
            }
        };
        ui.menu_button(RichText::new(label).font(theme::semibold(14.0)), |ui| {
            for &i in &folded {
                if self.folded_tab(ui, i) {
                    press = Some(TabPress::Bench(i));
                    ui.close();
                }
            }
            if !folded.is_empty() {
                ui.separator();
            }
            self.plus_menu(ui)
        })
        .response
        .on_hover_text(hint);
        if let Some(p) = press {
            self.tab_pressed(p);
        }
    }

    /// A tab with no room on the row, listed in "+": the live dot, as on
    /// a tab, while it listens, or the ring while its take opens, then its
    /// name. Returns whether it was picked.
    pub(super) fn folded_tab(&self, ui: &mut egui::Ui, i: usize) -> bool {
        let live = theme::pal(ui).live;
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::new(DOT_W, TAB_H), egui::Sense::hover());
            if self.bench_at(i).running() {
                ui.painter().circle_filled(
                    egui::pos2(dot.left() + DOT_R, dot.center().y),
                    DOT_R,
                    live,
                );
            } else if let Some(read) = opening(self.bench_at(i)) {
                read_progress::ring(ui, dot.center(), &read);
            }
            ui.button(self.tab_name(i))
                .on_hover_text(self.tab_hint(i))
                .clicked()
        })
        .inner
    }

    /// Remember the room the top row takes after the tab row with every
    /// pane group folded, from `from` (where the tab row ended) to the
    /// row's end, less the Stand and the Notes icons' `room` (none for one
    /// not drawn), for later frames' [`Self::tab_fit`]: the icons fold before
    /// any name is cut, whatever width the window had before.
    pub(super) fn tab_row_rest(ui: &egui::Ui, from: f32, room: [f32; 2]) {
        let [stand_w, notes_w] = room;
        let rest = ui.cursor().min.x - from - stand_w - notes_w;
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::new(REST_ID), rest);
            if stand_w > 0.0 {
                d.insert_temp(egui::Id::new(STAND_W_ID), stand_w);
            }
        });
    }

    /// Whether the Stand icon is on the bar this frame (#3336): only where
    /// the tab on show reads its whole name beside it and the tab row is
    /// as it is without it (Hugh 211 on #3345; #3354). Set by the tab
    /// row, by the window's width and every tab's name, never by which is
    /// on show, so switching tabs never adds or takes it away.
    pub(super) fn stand_on_bar(ctx: &egui::Context) -> bool {
        ctx.data(|d| d.get_temp(egui::Id::new(STAND_ON_ID)))
            .unwrap_or(true)
    }

    /// Whether the tab row leaves room for the Notes icon on the bar this
    /// frame (#4832), by the Stand icon's rule. It goes first: the pane has
    /// its tab on the window's edge, and View.
    pub(super) fn notes_on_bar(ctx: &egui::Context) -> bool {
        ctx.data(|d| d.get_temp(egui::Id::new(NOTES_ON_ID)))
            .unwrap_or(true)
    }

    /// Do what a press on the tab row asked for.
    pub(super) fn tab_pressed(&mut self, p: TabPress) {
        match p {
            TabPress::Watches => self.watches_view.view = View::Watches,
            TabPress::Bench(i) => {
                self.show_bench(i);
                self.watches_view.view = View::Bench;
            }
            TabPress::Close(i) => self.close_tab(i),
        }
    }

    /// Which bench tabs fit on the row and what each reads, leaving the
    /// room the rest of the top row takes with its icons folded. Names are whole while
    /// they fit; else each is cut to an even share, keeping its last word
    /// ([`cut_name`]). Where a name would be cut past its shortest form
    /// ([`least_name`], "Stat… 1"), or two tabs would read the same, the
    /// last tabs fold into "+", never the one on show. A cut name's hover
    /// names it whole.
    fn tab_fit(&self, ui: &egui::Ui) -> TabFit {
        let n = self.bench_count();
        let font = theme::semibold(12.5);
        let w = |t: &str| {
            ui.painter()
                .layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        };
        let names: Vec<String> = (0..n).map(|i| self.tab_name(i)).collect();
        let whole: Vec<f32> = names.iter().map(|t| w(t)).collect();
        let floor: Vec<f32> = names.iter().map(|t| w(&least_name(t))).collect();
        let close = |i: usize| if self.closable(i) { CLOSE_W } else { 0.0 };
        let around = TAB_PAD * 2.0 + DOT_W + ICON_W + ui.spacing().item_spacing.x;
        let (rest, stand_w) = ui.ctx().data(|d| {
            let get = |id| d.get_temp::<f32>(egui::Id::new(id));
            (
                get(REST_ID).unwrap_or(0.0),
                get(STAND_W_ID).unwrap_or(STAND_W),
            )
        });
        let plus = w("+") + TAB_PAD * 2.0;
        let more = w(" 9");
        let room = ui.available_width() - rest - plus - ROW_SLACK;
        // The row in `room` with `shown` on show.
        let fit_in = |room: f32, shown: usize| -> TabFit {
            let mut last = None;
            for k in (1..=n).rev() {
                let mut drawn: Vec<usize> = (0..k).collect();
                if shown >= k {
                    drawn[k - 1] = shown;
                }
                let folded: Vec<usize> = (0..n).filter(|i| !drawn.contains(i)).collect();
                let closes: f32 = drawn.iter().map(|&i| close(i)).sum();
                let left =
                    room - if folded.is_empty() { 0.0 } else { more } - k as f32 * around - closes;
                let used = |cap: f32| drawn.iter().map(|&i| whole[i].min(cap)).sum::<f32>();
                // The widest even share that fits: halve the step towards it.
                let (mut cap, mut step) = (0.0, whole.iter().copied().fold(0.0, f32::max));
                while step > SHARE_STEP_W {
                    if used(cap + step) <= left {
                        cap += step;
                    }
                    step /= 2.0;
                }
                if used(f32::INFINITY) <= left {
                    cap = f32::INFINITY;
                }
                let texts: Vec<String> = drawn
                    .iter()
                    .map(|&i| cut_name(&names[i], cap, &w))
                    .collect();
                let fits = drawn.iter().all(|&i| whole[i] <= cap || floor[i] <= cap);
                // Names given alike are the user's; cut alike, they fold.
                let unique = cap == f32::INFINITY
                    || texts
                        .iter()
                        .enumerate()
                        .all(|(a, t)| !texts[..a].contains(t));
                let fit = TabFit {
                    drawn: drawn.into_iter().zip(texts).collect(),
                    folded,
                };
                if fits && unique {
                    return fit;
                }
                last = Some(fit);
            }
            last.expect("a bench always shows")
        };
        // The Stand icon stays only where, beside it, whichever tab is on
        // show reads its whole name (Hugh 211, Vernon 387 on #3345) and
        // the row is as it is without it, so it never folds a tab into
        // "+" (#3354): by every tab's name and the width, never by the one
        // on show.
        let room_for = |icons: f32| {
            (0..n).all(|i| {
                let beside = fit_in(room - icons, i).drawn;
                beside == fit_in(room, i).drawn
                    && beside.iter().any(|(d, t)| *d == i && *t == names[i])
            })
        };
        // Both icons have the one size.
        let stand = room_for(stand_w);
        let notes = stand && room_for(stand_w + stand_w);
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::new(STAND_ON_ID), stand);
            d.insert_temp(egui::Id::new(NOTES_ON_ID), notes);
        });
        let icons = [stand, notes].iter().filter(|&&on| on).count();
        fit_in(room - icons as f32 * stand_w, self.shown_at)
    }

    /// The Watches tab, a segment like the switch it replaces.
    fn plain_tab(&self, ui: &mut egui::Ui, name: &str, picked: bool) -> egui::Response {
        let p = theme::pal(ui);
        let text = match picked {
            true => RichText::new(name)
                .font(theme::semibold(12.5))
                .color(p.text),
            false => RichText::new(name).size(12.5).color(p.text_secondary),
        };
        ui.spacing_mut().button_padding = Vec2::new(TAB_PAD, 2.0);
        ui.add(
            egui::Button::new(text)
                .fill(if picked { p.raised } else { p.control })
                .stroke(egui::Stroke::NONE)
                .frame_when_inactive(picked)
                .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS - 1))
                .min_size(Vec2::new(0.0, TAB_H)),
        )
    }

    /// Bench `i`'s tab: the live dot while it listens, its station's icon
    /// in its colour (in the text colour on show, over the tint), its
    /// name, and on hover a × where it can close, in whose room a ring
    /// shows while a take opens. On show, a station's tab
    /// is tinted its colour (#3225). Returns what was pressed on it.
    fn bench_tab(
        &self,
        ui: &mut egui::Ui,
        i: usize,
        name: &str,
        picked: bool,
        closable: bool,
    ) -> Option<TabPress> {
        let p = theme::pal(ui);
        let b = self.bench_at(i);
        let running = b.running();
        // A take's own tab is no station's: no icon, no colour.
        let station = (!b.take_only).then_some(b.station);
        let colour = station.map(|s| self.station_colour(ui, s));
        let font = match picked {
            true => theme::semibold(12.5),
            false => egui::FontId::proportional(12.5),
        };
        let color = if picked { p.text } else { p.text_secondary };
        let galley = ui.painter().layout_no_wrap(name.to_string(), font, color);
        let dot = if running { DOT_W } else { 0.0 };
        let icon = if station.is_some() { ICON_W } else { 0.0 };
        let close = if closable { CLOSE_W } else { 0.0 };
        let w = TAB_PAD * 2.0 + dot + icon + galley.size().x + close;
        let (rect, tab) = ui.allocate_exact_size(Vec2::new(w, TAB_H), egui::Sense::click());
        let x_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - TAB_PAD - CLOSE_W, rect.top()),
            Vec2::new(CLOSE_W + TAB_PAD / 2.0, TAB_H),
        );
        let x = closable
            .then(|| ui.interact(x_rect, ui.id().with(("close tab", i)), egui::Sense::click()));
        let hovered = tab.hovered() || x.as_ref().is_some_and(egui::Response::hovered);
        let painter = ui.painter();
        if picked || hovered {
            let fill = match (picked, colour) {
                (true, Some(c)) => stations::tab_tint(ui, c),
                (true, None) => p.raised,
                (false, _) => p.control_hover,
            };
            painter.rect_filled(
                rect,
                egui::CornerRadius::same(theme::CONTROL_RADIUS - 1),
                fill,
            );
        }
        let mut left = rect.left() + TAB_PAD;
        if running {
            painter.circle_filled(egui::pos2(left + DOT_R, rect.center().y), DOT_R, p.live);
            left += DOT_W;
        }
        if let (Some(s), Some(c)) = (station, colour) {
            let at = egui::Rect::from_min_size(
                egui::pos2(left, rect.center().y - ICON / 2.0),
                Vec2::splat(ICON),
            );
            // On the tab on show, tinted in the station's colour, the icon
            // is in the tab's text colour (Hugh 205).
            let ink = if picked { color } else { c };
            crate::icons::draw(painter, at, self.station_icon(s), ink);
            left += ICON_W;
        }
        let top = rect.center().y - galley.size().y / 2.0;
        painter.galley(egui::pos2(left, top), galley, color);
        let mut press = None;
        if let Some(x) = x {
            if hovered {
                let c = match x.hovered() {
                    true => p.text,
                    false => p.text_secondary,
                };
                let at = egui::pos2(rect.right() - TAB_PAD - CLOSE_W / 2.0, rect.center().y);
                let r = CLOSE_ARM;
                let stroke = egui::Stroke::new(CLOSE_STROKE, c);
                painter.line_segment([at + Vec2::new(-r, -r), at + Vec2::new(r, r)], stroke);
                painter.line_segment([at + Vec2::new(-r, r), at + Vec2::new(r, -r)], stroke);
            } else if let Some(read) = opening(b) {
                let at = egui::pos2(rect.right() - TAB_PAD - CLOSE_W / 2.0, rect.center().y);
                read_progress::ring(ui, at + Vec2::new(RING_SHIFT, 0.0), &read);
            }
            if x.on_hover_text(CLOSE_HINT).clicked() {
                press = Some(TabPress::Close(i));
            }
        }
        if tab.on_hover_text(self.tab_hint(i)).clicked() && press.is_none() {
            press = Some(TabPress::Bench(i));
        }
        press
    }

    /// The "+" menu, a separator between each group: the microphones no
    /// station has, listing them first if they haven't been; Open a Take
    /// ([`Self::take_menu`]); and Open a Take From a Folder….
    fn plus_menu(&mut self, ui: &mut egui::Ui) {
        let chosen = self.free_mics_menu(ui);
        ui.separator();
        let take = self.take_menu(ui);
        ui.separator();
        if ui.button(OPEN_TAKE.0).on_hover_text(OPEN_TAKE.1).clicked() {
            ui.close();
            self.open_take_tab_asked();
        }
        if let Some(pick) = chosen {
            self.plus_picked(pick);
        }
        if let Some(pick) = take {
            self.take_picked(pick);
        }
    }

    /// "+"'s microphones no station has, each adding a station on it; or,
    /// with none, a dim line saying why. The one picked, if any.
    pub(super) fn free_mics_menu(&mut self, ui: &mut egui::Ui) -> Option<PlusPick> {
        if !self.bench.recording.devices_listed {
            ui.weak("Looking for microphones…");
            self.ensure_devices();
            ui.ctx().request_repaint();
            return None;
        }
        let choices = self.input_choices();
        if choices.is_empty() {
            ui.weak("No microphone found");
            return None;
        }
        let note = timegrapher_core::capture::default_note(&choices);
        let free: Vec<_> = choices
            .into_iter()
            .filter(|c| matches!(self.plus_pick(&c.id), PlusPick::New(_)))
            .collect();
        match free.is_empty() {
            true => drop(ui.weak(EVERY_MIC_HAS_A_STATION)),
            false => drop(note.map(|n| ui.weak(n))),
        }
        let mut chosen = None;
        for c in free {
            if ui
                .button(&c.label)
                .on_hover_text("Add a station on this microphone and open its tab")
                .clicked()
            {
                chosen = Some(PlusPick::New(c.id));
                ui.close();
            }
        }
        chosen
    }

    /// "+" › Open a Take: the watches in the Watches list's order, then
    /// Unsorted Takes, each a menu of its latest takes
    /// ([`Self::watch_takes_menu`]). Greyed with no Watches folder.
    pub(super) fn take_menu(&self, ui: &mut egui::Ui) -> Option<TakePick> {
        let Ok(Some(l)) = &self.library else {
            ui.add_enabled(false, egui::Button::new(OPEN_A_TAKE))
                .on_disabled_hover_text(NO_WATCHES_FOLDER);
            return None;
        };
        let mut pick = None;
        ui.menu_button(OPEN_A_TAKE, |ui| {
            theme::submenu_on_top(ui);
            theme::long_menu(ui, |ui| {
                for e in watches::shown(l, "", self.watches_view.watch_sort) {
                    pick = pick.take().or(self.watch_takes_menu(ui, e, &e.watch.name));
                }
                ui.separator();
                pick = pick
                    .take()
                    .or(self.watch_takes_menu(ui, &l.unsorted, UNSORTED_TAKES));
            });
        });
        pick
    }

    /// A watch's menu under "+" › Open a Take, named `name`: its takes,
    /// newest first, at most [`TAKES_LISTED`], each by its start and
    /// position, one being recorded marked so; then Show All in Watches.
    /// Greyed with no takes.
    fn watch_takes_menu(
        &self,
        ui: &mut egui::Ui,
        e: &library::WatchEntry,
        name: &str,
    ) -> Option<TakePick> {
        let name = name.atom_max_width(theme::MENU_NAME_W);
        if e.takes.is_empty() {
            ui.add_enabled(false, egui::Button::new(name))
                .on_disabled_hover_text(NO_TAKES_YET);
            return None;
        }
        let mut pick = None;
        ui.menu_button(name, |ui| {
            theme::submenu_on_top(ui);
            for t in e.takes.iter().take(TAKES_LISTED) {
                let dir = e.take_dir(t);
                let mut b =
                    egui::Button::new(watches::take_menu_words(t, &dir, self.position_names));
                if self.take_recorded_on(&dir).is_some() {
                    b = b.shortcut_text(RECORDING);
                }
                if ui.add(b).clicked() {
                    pick = Some(TakePick::Take(dir));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(SHOW_ALL).clicked() {
                pick = Some(TakePick::Watch(e.watch.id.clone()));
                ui.close();
            }
        });
        pick
    }

    /// The bench recording into the take in `dir`, in tab order, if any.
    pub(super) fn take_recorded_on(&self, dir: &Path) -> Option<usize> {
        (0..self.bench_count()).find(|&i| {
            let b = self.bench_at(i);
            b.running() && b.session.mic() && b.take_held().as_deref() == Some(dir)
        })
    }

    /// Do a pick in "+" › Open a Take: a take opens in a tab of its own,
    /// or shows the tab that has it ([`Self::open_take_tab`]); Show All
    /// in Watches shows the watch in Watches, as picking it in the list
    /// does.
    pub(super) fn take_picked(&mut self, pick: TakePick) {
        match pick {
            TakePick::Take(dir) => self.open_take_tab(dir),
            TakePick::Watch(id) => {
                self.watches_view.view = View::Watches;
                match id.is_empty() {
                    true => self.unsorted_clicked(),
                    false => self.list_pick(id),
                }
            }
        }
    }

    /// "+" › Open a Take From a Folder…: ask which take, in a dialog starting in the
    /// Watches folder, then open it in a tab of its own
    /// ([`Self::open_take_tab`]).
    pub(super) fn open_take_tab_asked(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Open a Take in a Tab of Its Own");
        if let Some(dir) = self.library_root().filter(|d| d.is_dir()) {
            d = d.set_directory(dir);
        }
        self.pick(Picker::one(d, Pick::Folder, Self::open_take_tab));
    }

    /// Open the first file or folder dropped on the window, where the
    /// desktop passes drops on (not yet on Wayland). While a question is
    /// open it does nothing: the question is about the tab on show.
    pub(super) fn open_dropped(&mut self, ctx: &egui::Context) {
        let paths = |i: &egui::InputState| -> Vec<PathBuf> {
            (i.raw.dropped_files.iter().filter_map(|f| f.path.clone())).collect()
        };
        let free = theme::takes_keys(ctx, egui::LayerId::background());
        let asking = !free || self.confirm.is_some();
        let dropped = ctx.input(paths);
        if asking || self.drop_photos(&dropped) {
            return;
        }
        if let Some(p) = dropped.into_iter().next() {
            self.open_take_tab(p);
        }
    }

    /// Open `take` in a tab of its own, asking first whether to add one from
    /// outside the watches to the watch picked, or another
    /// ([`Self::open_ask_for`]).
    pub(super) fn open_take_tab(&mut self, take: PathBuf) {
        let ask = self.open_ask_for(&take);
        self.open_in_tab(take, ask);
    }

    /// Open `take` in a tab of its own and show it, once `ask` is answered.
    /// A take some tab already shows or records into shows that tab instead,
    /// and one whose read failed is read again on its own ([`Self::tab_with`],
    /// [`Bench::take_not_read`]): one bench per take.
    pub(super) fn open_in_tab(&mut self, take: PathBuf, ask: Option<OpenAsk>) {
        if let Some((i, held)) = self.tab_with(&take) {
            self.watches_view.view = View::Bench;
            self.show_tab_with(i, &take, &held);
            self.bench.keeping.take_picked = Some(held);
            return;
        }
        let unread = (0..self.bench_count()).find(|&i| {
            let b = self.bench_at(i);
            b.take_only && b.take_not_read().as_ref() == Some(&take)
        });
        if let Some(i) = unread {
            self.watches_view.view = View::Bench;
            self.show_bench(i);
            return self.open_recording(&take, true);
        }
        self.show_new_take_tab(&take);
        self.bench.keeping.take_picked = Some(take.clone());
        match ask {
            Some(a) => self.bench.keeping.open_ask = Some(a),
            None => self.open_recording(&take, true),
        }
        self.take_tab_settled();
    }

    /// Add a tab for `take` alone and show it, to go back to the tab and
    /// view on show if it opens nothing.
    pub(super) fn show_new_take_tab(&mut self, take: &Path) {
        let back = (self.shown_at, self.watches_view.view);
        self.watches_view.view = View::Bench;
        let i = self.add_take_bench(take);
        self.show_bench(i);
        self.bench.back_to = Some(back);
    }

    /// The tab that already has the take at `path`, showing it or saving
    /// into it, the one on show first, and that take as the tab has it.
    /// Two tabs with one take would each save its marks over the other's
    /// ([`timegrapher_core::take_path::shares_marks`], #3943).
    fn tab_with(&self, path: &Path) -> Option<(usize, PathBuf)> {
        let on_show = std::iter::once(self.shown_at);
        on_show
            .chain((0..self.bench_count()).filter(|&i| i != self.shown_at))
            .find_map(|i| Some((i, self.bench_at(i).has_take(path)?)))
    }

    /// The take here whose read failed ([`Bench::take_not_read`]), to be read
    /// again. Opened in another tab since, it is that tab's (#4152).
    pub(super) fn take_to_read_again(&self) -> Option<PathBuf> {
        let waits = self.bench.take_not_read();
        waits.filter(|t| self.tab_with(t).is_none())
    }

    /// Show tab `i`, which has `held`, asked for `path`. Where one is only
    /// a recording in the other, the status line says so, in words that stay
    /// so on any tab turned to since. One that couldn't follow a pick made
    /// on another tab is read again (#4565).
    fn show_tab_with(&mut self, i: usize, path: &Path, held: &Path) {
        self.show_bench(i);
        if self.bench.take.pick_unread {
            return self.open_recording(held, true);
        }
        let (asked, held_name) = (capture_label(path), capture_label(held));
        match (path.is_dir(), held.is_dir()) {
            (false, true) => self.info_msg(format!(
                "\"{asked}\" is part of \"{held_name}\", which is already open."
            )),
            (true, false) => self.info_msg(format!(
                "\"{held_name}\", a recording in \"{asked}\", is already open."
            )),
            _ => {}
        }
    }

    /// Whether another tab already has the take at `path`: that tab shows,
    /// and nothing is opened (#3943). A take the tab on show has is opened
    /// there again.
    pub(super) fn goes_to_its_tab(&mut self, path: &Path) -> bool {
        match self.tab_with(path) {
            Some((i, held)) if i != self.shown_at => {
                self.watches_view.view = View::Bench;
                self.show_tab_with(i, path, &held);
                true
            }
            _ => false,
        }
    }

    /// A take's own tab holds its take, or a plan run opened over it, and
    /// nothing else, so a take tab with neither on show and nothing left that could open one (no read
    /// under way, no Open question, no add to a watch, no question asked
    /// on it) goes. That is an open that failed or was called off, or a
    /// take let go later: New Session, another watch picked, the take
    /// deleted or kept elsewhere (Vernon 259, Walter 192), or Stop while
    /// it is read, which keeps nothing of a read whole. One whose take was
    /// shown and then failed to be read again stays (#4061). One that never
    /// showed its take brings back the tab and view shown before it; any
    /// other closes as × closes it, and the tab on show stays. Each frame,
    /// for every bench.
    pub(super) fn take_tab_settled(&mut self) {
        let empty = (0..self.bench_count()).find(|&i| {
            let b = self.bench_at(i);
            let k = &b.keeping;
            let asked = i == self.shown_at && self.confirm.is_some();
            // Shown before, it waits for a beat rate that reads it (#4061).
            let waits = b.back_to.is_none() && b.take_not_read().is_some();
            b.take_only
                && !waits
                && b.take_on_show().is_none()
                && b.recording.batch.is_none()
                && b.test.run_down.is_none()
                && k.open_ask.is_none()
                && k.take_add.is_none()
                && !asked
        });
        for b in std::iter::once(&mut self.bench).chain(&mut self.hidden) {
            // Read whole, not only begun: a read called off still goes
            // back.
            if b.take_on_show().is_some() && b.recording.batch.is_none() {
                b.back_to = None;
            }
        }
        let Some(i) = empty else {
            return;
        };
        if self.bench_count() < 2 {
            // Every station has its tab beside it: never alone.
            return;
        }
        let (shown, view) = (self.shown_at, self.watches_view.view);
        self.show_bench(i);
        // Its message names no tab: this one goes.
        let gone = self.tab_of(&self.bench);
        self.message_from.take_if(|f| *f == gone);
        let back = self.bench.back_to.take();
        self.close_bench_now(true);
        match back {
            // The tab opened last, so the one before it keeps its place.
            Some((tab, view)) if shown == i => {
                self.show_bench(tab);
                self.watches_view.view = view;
            }
            // Another tab on show stays on show.
            _ if shown != i => {
                self.show_bench(if shown > i { shown - 1 } else { shown });
                self.watches_view.view = view;
            }
            _ => {}
        }
    }

    /// What picking microphone `id` in the "+" menu does.
    pub(super) fn plus_pick(&self, id: &str) -> PlusPick {
        match (0..self.stations.len()).find(|&j| self.station_mic(j) == Some(id)) {
            Some(j) => PlusPick::Held(j),
            None => PlusPick::New(id.to_string()),
        }
    }

    /// Do a pick in the "+" menu: add a station on the microphone, and
    /// show its tab.
    pub(super) fn plus_picked(&mut self, pick: PlusPick) {
        let PlusPick::New(id) = pick else {
            return;
        };
        let station = self.add_station_on(Some(id));
        self.station_tabs_settled();
        self.show_station(station);
        self.watches_view.view = View::Bench;
    }

    /// Every station has its tab (#3259): one is added, last in tab
    /// order, for each station that has none, at launch and when a
    /// station is added. Each frame.
    pub(super) fn station_tabs_settled(&mut self) {
        for s in 0..self.stations.len() {
            self.add_bench(s);
        }
    }

    /// Whether bench `i`'s tab has a ×: only a take's own tab, and never
    /// the last bench (the app always holds one). A station's tab goes
    /// only with its station ([`Self::remove_station_asked`]).
    pub(super) fn closable(&self, i: usize) -> bool {
        self.bench_count() > 1 && self.bench_at(i).take_only
    }

    /// Remove Station on station `i`'s card: its tab is closed first,
    /// asking what the × asks where it is recording or holds sound not
    /// saved ([`Confirm::CloseBench`]; the station goes once that is
    /// answered, in [`Self::close_bench_now`]), then the station is
    /// removed. Where [`Self::remove_refused`] says why not, nothing is
    /// shown, asked or closed.
    pub(super) fn remove_station_asked(&mut self, i: usize) {
        if i >= self.stations.len() || self.remove_refused().is_some() {
            return;
        }
        let Some(tab) = (0..self.bench_count()).find(|&t| self.bench_at(t).listens_for(i)) else {
            return self.remove_station(i);
        };
        self.show_bench(tab);
        self.look_at_saved_copy();
        self.station_removing = Some(i);
        self.note_try();
        match self.close_asks() {
            true => self.confirm = Some(Confirm::CloseBench),
            false => self.close_bench_now(false),
        }
    }

    /// Whether closing the bench on show asks first: it is recording, or
    /// holds sound or changes not saved, a Quick Listen's sound too: its
    /// tab goes with it, and removing a station says nothing of sound. Or a
    /// test plan runs on it, between its steps too (#3862).
    pub(super) fn close_asks(&self) -> bool {
        self.running() || self.plan_running() || self.line_pick_asks() || self.note_alone()
    }

    /// The × on bench `i`'s tab, a take's own: it shows, then closes,
    /// asking first where [`Self::close_asks`] says. The last bench stays.
    pub(super) fn close_tab(&mut self, i: usize) {
        if i >= self.bench_count() || !self.closable(i) {
            return;
        }
        self.show_bench(i);
        self.watches_view.view = View::Bench;
        self.station_removing = None;
        self.note_try();
        match self.close_asks() {
            true => self.confirm = Some(Confirm::CloseBench),
            false => self.close_bench_now(false),
        }
    }

    /// Close the bench on show: it stops and finishes its save as at a
    /// quit ([`Self::bench_exit`]; with `answered` false its unsaved sound
    /// is kept for the next start to offer back), and the tab before it
    /// shows (the one after, for the first). A station's tab closes only
    /// for Remove Station ([`Self::remove_station_asked`]): its station
    /// goes with it.
    pub(super) fn close_bench_now(&mut self, answered: bool) {
        let removing = self.station_removing.take();
        if self.bench.keeping.positions_json.is_some() {
            self.info_msg(
                "Wait for the Positions Test JSON export to finish before closing its tab.".into(),
            );
            return;
        }
        if self.bench_count() < 2 {
            return;
        }
        // Refused since it was asked: the E-STOP pressed under its question
        // (#3420).
        if let (Some(_), Some(why)) = (removing, self.remove_refused()) {
            return self.info_msg(why);
        }
        let station = self.shown_station();
        let i = self.shown_at;
        let name = self.tab_name(i);
        // A plan under way ends with it as Stop Plan ends it, and a run
        // keeping its analysis alone as Stop Test does (#3896).
        if self.plan_running() {
            self.stop_plan();
        } else if self.running() {
            self.kept_run_ends();
        }
        // One that couldn't be written is written again in a minute, so the
        // station stays until it is.
        if self.wait_for_kept() && !answered {
            return;
        }
        self.bench_exit(answered);
        self.note_leaves();
        self.show_bench(if i > 0 { i - 1 } else { 1 });
        let h = self.hidden_index(i);
        let gone = self.hidden.remove(h);
        if self.shown_at > i {
            self.shown_at -= 1;
        }
        if let Some(keep) = gone.keeping.take_keep {
            self.keep_goes_on(keep);
        }
        applog::info(&format!("bench closed for {name}"));
        if let Some(s) = station.filter(|&s| removing == Some(s)) {
            self.remove_station(s);
        }
    }

    /// Keep Analysis Only's work on a take goes on from another tab once
    /// the one it was started from closes (#4723); with none free, it stops
    /// and the status bar says so.
    fn keep_goes_on(&mut self, keep: (PathBuf, String, AnalysisSave)) {
        let mut tabs = std::iter::once(&mut self.bench).chain(&mut self.hidden);
        match tabs.find(|b| b.keeping.take_keep.is_none()) {
            Some(b) => b.keeping.take_keep = Some(keep),
            None => self.info_msg(format!(
                "\"{}\" keeps its sound: Keep Analysis Only stopped as its tab closed.",
                file_name(&keep.0)
            )),
        }
    }
}

/// How far bench `b` has got with opening its take, on a take's own tab.
fn opening(b: &bench::Bench) -> Option<read_progress::ReadProgress> {
    let read = b.recording.batch.as_ref().filter(|_| b.take_only)?;
    Some(read_progress::ReadProgress::of(read))
}

/// What a take's own tab `b` holds, by its own name: the take's folder or
/// file name, or the plan whose run is open there.
fn own_name(b: &bench::Bench) -> String {
    if let Some(r) = &b.test.run_down {
        return r.plan().to_string();
    }
    let k = &b.keeping.opened_path;
    let path = if k.is_empty() {
        &b.recording.file_path
    } else {
        k
    };
    capture_label(Path::new(path.trim()))
}

/// The tab name of the take `own`, by its folder, of `watch` (#4758):
/// "Datejust"; with other takes of that watch open, `others` by their
/// folders, its date too, "Datejust · 2026-12-23", and with one of them of
/// that date, its time, "Datejust · 2026-12-23 09.54". The take's own name
/// where its folder doesn't give them, or one of them began that very
/// minute.
fn watch_tab_name(watch: &str, own: &str, others: &[String]) -> String {
    if others.is_empty() {
        return watch.to_string();
    }
    // `2026-12-23T09:54`: the date, then the time.
    let start = |name: &str| {
        let s = library::named_start(name)?;
        let (date, time) = s.split_once('T')?;
        Some((date.to_string(), time.replace(':', ".")))
    };
    let Some((date, time)) = start(own) else {
        return own.to_string();
    };
    let others: Vec<_> = others.iter().filter_map(|o| start(o)).collect();
    if others.contains(&(date.clone(), time.clone())) {
        return own.to_string();
    }
    match others.iter().any(|o| o.0 == date) {
        true => format!("{watch}{DATED}{date} {time}"),
        false => format!("{watch}{DATED}{date}"),
    }
}

/// Whether `t` is a take's date, or its date and time, as on a tab.
fn is_date(t: &str) -> bool {
    library::named_start(t).is_some() || library::named_start(&format!("{t} 00.00")).is_some()
}

/// A tab's name as the text that may be cut and the end kept whole: a
/// take's date, with its time where it has one ([`watch_tab_name`]), else
/// the last word. None for a name of one word.
fn kept_end(name: &str) -> Option<(&str, &str)> {
    (name.rsplit_once(DATED).filter(|(_, end)| is_date(end))).or_else(|| name.rsplit_once(' '))
}

/// A bench tab's name no wider than `cap` by `w`, as far as it can be:
/// whole if it fits; else its end ([`kept_end`]) kept whole and the text
/// before it cut with "…" ("Sta… 12", "Grand… Datejust"), down to
/// "… 12", and for a take's date "… 12-23". A name of one word is never cut.
pub(super) fn cut_name(name: &str, cap: f32, w: &dyn Fn(&str) -> f32) -> String {
    if w(name) <= cap {
        return name.to_string();
    }
    let Some((head, tail)) = kept_end(name) else {
        return name.to_string();
    };
    let cuts = head.char_indices().map(|(i, _)| i).rev();
    for at in std::iter::once(head.len()).chain(cuts) {
        let t = format!("{}… {tail}", &head[..at]);
        if w(&t) <= cap {
            return t;
        }
    }
    // Narrower still, a take's date and time go down to the time, and its
    // date alone to the month and day.
    let whole = format!("… {tail}");
    let least = (tail.split_once(' '))
        .or_else(|| tail.split_once('-'))
        .filter(|_| is_date(tail) && w(&whole) > cap);
    least.map_or(whole, |(_, end)| format!("… {end}"))
}

/// A bench tab's shortest form (#3354): the first four letters of the
/// text before its end ([`kept_end`]), "…" and that end ("Stat… 1"); the
/// name whole where that text is four letters or fewer, or the name is
/// one word.
fn least_name(name: &str) -> String {
    match kept_end(name) {
        Some((head, tail)) if head.chars().nth(4).is_some() => {
            let head: String = head.chars().take(4).collect();
            format!("{head}… {tail}")
        }
        _ => name.to_string(),
    }
}

/// A tab's height, as the switch's segments were.
const TAB_H: f32 = 20.0;
