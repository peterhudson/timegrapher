//! The positions the watch can be put in from the Current Position card,
//! the keys that pick them, and the 6 | 10 choice of how many the card
//! offers (#1473). Every name and code is core's
//! ([`timegrapher_core::session::Position`]); this only orders them for
//! the card and maps them to keys.

use eframe::egui;
pub use timegrapher_core::position_names::PositionNames as Names;
use timegrapher_core::session::{Position as Core, Quarters};
use timegrapher_core::stop::typed::Typed;

/// The names positions are shown in, as Settings › General › Position
/// Names sets them (#1994): kept in the window's context each frame, so
/// a table or chart drawn from `ui` alone shows them too.
pub fn names(ctx: &egui::Context) -> Names {
    ctx.data(|d| d.get_temp(names_id())).unwrap_or_default()
}

/// Set the names [`names`] gives.
pub(crate) fn set_names(ctx: &egui::Context, names: Names) {
    ctx.data_mut(|d| d.insert_temp(names_id(), names));
}

fn names_id() -> egui::Id {
    egui::Id::new("position names")
}

/// A position on the Current Position card: the six standard test
/// positions, and the four 45° stops between the upright ones; and a
/// Dynamic Poise test's dial stops of 12 or 16 (#3062, step A2), which
/// the card has no button for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    DialUp,
    DialDown,
    CrownUp,
    CrownDown,
    CrownLeft,
    CrownRight,
    Up1h30,
    Up4h30,
    Up7h30,
    Up10h30,
    /// Upright with this quarter hour at the top, off the eight (core's
    /// [`Core::Dial`]).
    Dial(Quarters),
    /// Angles typed for a stand, a My List stop (#3062, step A1d2): its
    /// own row, never one of the named positions (core's
    /// [`Core::Typed`]). The card has no button for it.
    Typed(Typed),
}

impl Position {
    /// The six standard ones, in the card's order.
    pub const ALL: [Position; 6] = [
        Position::DialUp,
        Position::DialDown,
        Position::CrownUp,
        Position::CrownDown,
        Position::CrownLeft,
        Position::CrownRight,
    ];

    /// The four 45° stops, in hour order: the card's second row at 10.
    pub const HALF_HOURS: [Position; 4] = [
        Position::Up1h30,
        Position::Up4h30,
        Position::Up7h30,
        Position::Up10h30,
    ];

    /// All ten, the six then the four.
    pub const TEN: [Position; 10] = [
        Position::DialUp,
        Position::DialDown,
        Position::CrownUp,
        Position::CrownDown,
        Position::CrownLeft,
        Position::CrownRight,
        Position::Up1h30,
        Position::Up4h30,
        Position::Up7h30,
        Position::Up10h30,
    ];

    /// The six, or all ten, as the card offers them.
    pub fn offered(ten: bool) -> &'static [Position] {
        if ten {
            &Position::TEN
        } else {
            &Position::ALL
        }
    }

    /// A position by any name the session files take: DU, CH, "dial up",
    /// 1H30…
    pub(crate) fn from_name(s: &str) -> Option<Position> {
        Self::of_core(Core::parse(s)?)
    }

    /// The window's position for core's: one of the ten, or a dial stop.
    pub(crate) fn of_core(p: Core) -> Option<Position> {
        match p {
            Core::Dial(q) => Some(Position::Dial(q)),
            Core::Typed(t) => Some(Position::Typed(t)),
            p => Position::TEN.into_iter().find(|q| q.core() == p),
        }
    }

    /// Every position the window can show: the ten, then each dial stop
    /// round the dial from 12H. The names are made once over these.
    pub(crate) fn every() -> &'static [Position] {
        static EVERY: std::sync::OnceLock<Vec<Position>> = std::sync::OnceLock::new();
        EVERY.get_or_init(|| {
            let dial = Core::upright_round().into_iter().filter_map(|c| match c {
                Core::Dial(q) => Some(Position::Dial(q)),
                _ => None,
            });
            let mut v: Vec<Position> = Position::TEN.to_vec();
            v.extend(dial);
            v
        })
    }

    /// Its place in [`Position::every`].
    fn slot(self) -> usize {
        Position::every()
            .iter()
            .position(|p| *p == self)
            .unwrap_or(0)
    }

    /// Core's position, which names it.
    pub fn core(self) -> Core {
        match self {
            Position::DialUp => Core::CH,
            Position::DialDown => Core::CB,
            Position::CrownUp => Core::H3,
            Position::CrownDown => Core::H9,
            Position::CrownLeft => Core::H6,
            Position::CrownRight => Core::H12,
            Position::Up1h30 => Core::H1h30,
            Position::Up4h30 => Core::H4h30,
            Position::Up7h30 => Core::H7h30,
            Position::Up10h30 => Core::H10h30,
            Position::Dial(q) => Core::Dial(q),
            Position::Typed(t) => Core::Typed(t),
        }
    }

    /// The short code on its button: DU … CR, and 1H30 … for the 45°
    /// stops, which have no other.
    pub fn code(self) -> &'static str {
        // Typed angles' code names them with their angles, "Wrist Out
        // (tilt 30°, rotation 90°)", as the session file keeps them.
        self.core().file_code()
    }

    /// Witschi's name: the hour that points up standing, CH and CB (cadran
    /// haut, cadran bas) lying flat.
    pub fn witschi(self) -> &'static str {
        self.core().code()
    }

    pub fn name(self) -> &'static str {
        self.core().name()
    }

    /// "Crown Up (CU, 3H)", "Dial Up (DU)", "1:30 Up (1H30)": core's
    /// display label, made once so the strip's bands can keep it.
    pub fn label(self) -> &'static str {
        if let Position::Typed(t) = self {
            return t.name();
        }
        static LABELS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        let labels = LABELS.get_or_init(|| {
            Position::every()
                .iter()
                .map(|p| p.core().display_label())
                .collect()
        });
        &labels[self.slot()]
    }

    /// Its button code in `names` (#1994): "CU", "3H", "9 Down", "PU",
    /// "7:30 Down". [`Position::code`] is Crown's, which ids and keys use.
    pub fn code_in(self, names: Names) -> &'static str {
        &self.shown(names)[0]
    }

    /// Its name in words in `names`: "Crown Up", "9 Down".
    pub fn name_in(self, names: Names) -> &'static str {
        &self.shown(names)[1]
    }

    /// Core's label in `names`, "9 Down"; Crown's is
    /// [`Position::label`].
    pub fn label_in(self, names: Names) -> &'static str {
        &self.shown(names)[2]
    }

    /// A label [`Position::label`] gave, as shown in `names`; any other
    /// label as it is.
    pub fn relabel(label: &'static str, names: Names) -> &'static str {
        Position::every()
            .iter()
            .find(|p| p.label() == label)
            .map_or(label, |p| p.label_in(names))
    }

    /// Its code to show beside its name in `names`, "CU", "3H"; none in
    /// Hour Down upright, whose code is its name, "9 Down" (core
    /// `short_beside_in`, #3137).
    pub fn code_beside(self, names: Names) -> Option<&'static str> {
        Some(self.shown(names)[4].as_str()).filter(|c| !c.is_empty())
    }

    /// Its name with the code beside it in `names`, "Crown Up (CU)", "3 Up
    /// (3H)"; the name alone in Hour Down, "9 Down" (#3137).
    pub fn named(self, names: Names) -> String {
        with_codes(
            self.name_in(names),
            self.code_beside(names).unwrap_or_default(),
        )
    }

    /// The tag a strip stretch too narrow for its name shows: "9",
    /// "7:30" in Hour Down upright, else the code, "CU", "DU" (core
    /// `tag_in`, Hugh 197 on #3254).
    pub fn tag_in(self, names: Names) -> &'static str {
        &self.shown(names)[5]
    }

    /// Its other names for a hover, "Also: Crown Up, CU, 3H, PU", or empty.
    pub fn also_in(self, names: Names) -> &'static str {
        &self.shown(names)[3]
    }

    /// Core's code, name, label, other names, code beside the name and tag in
    /// `names`, made once each so the strip's bands can keep them.
    fn shown(self, names: Names) -> &'static [String; 6] {
        if let Position::Typed(t) = self {
            return typed_shown(t);
        }
        static SHOWN: std::sync::OnceLock<Vec<[String; 6]>> = std::sync::OnceLock::new();
        let shown = SHOWN.get_or_init(|| {
            Names::ALL
                .into_iter()
                .flat_map(|n| {
                    Position::every().iter().map(move |p| {
                        let c = p.core();
                        [
                            c.short_in(n),
                            c.words_in(n),
                            c.label_in(n),
                            c.also_in(n).unwrap_or_default(),
                            c.short_beside_in(n).unwrap_or_default(),
                            c.tag_in(n),
                        ]
                    })
                })
                .collect()
        });
        let n = Names::ALL.iter().position(|n| *n == names).unwrap_or(0);
        &shown[n * Position::every().len() + self.slot()]
    }

    /// Whether this is one of the four 45° stops, shown only at 10.
    pub fn is_half_hour(self) -> bool {
        self.core().is_half_hour()
    }

    /// How the watch lies, for its picture on the Current Position card
    /// and a guided test's step drawing: core's pose
    /// ([`timegrapher_core::pose::pose`]), the face seen and the hour at
    /// the top.
    /// None for typed angles, which no such picture shows: they are
    /// named and given as angles instead.
    pub(crate) fn lying(self) -> Option<crate::icons::Lying> {
        use crate::icons::Lying;
        use timegrapher_core::pose::{pose, Face};
        if self.is_typed() {
            return None;
        }
        let seen = pose(self.core());
        Some(match (seen.face, seen.top_deg) {
            (_, Some(deg)) => Lying::Top(deg as f32),
            (Face::Dial, None) => Lying::DialUp,
            (Face::Back, None) => Lying::DialDown,
        })
    }

    /// Whether this is typed angles, not a position the app names.
    pub fn is_typed(self) -> bool {
        matches!(self, Position::Typed(_))
    }

    /// The key that puts the watch here (Peter's pick, 12 Nov): U and D
    /// lying, and standing the last digit of the hour at the top, so 3H is
    /// 3, 12H is 2, 4H30 is 4 and 10H30 is 0.
    pub fn key_name(self) -> &'static str {
        match self {
            Position::DialUp => "U",
            Position::DialDown => "D",
            // No key: a dial stop or typed angles are turned to by their
            // test alone.
            Position::Dial(_) | Position::Typed(_) => "",
            p => {
                let code = p.witschi();
                let hour = code.split('H').next().unwrap_or(code);
                &hour[hour.len() - 1..]
            }
        }
    }

    pub fn key(self) -> Option<egui::Key> {
        egui::Key::from_name(self.key_name())
    }

    /// The position whose key this is, if any.
    pub fn of_key(key: egui::Key) -> Option<Position> {
        Position::TEN.into_iter().find(|p| p.key() == Some(key))
    }
}

/// A position's name with its codes after it, "Crown Up (CU · 3H)"; the
/// name alone where it has none beside it, "9 Down" (#3137).
pub fn with_codes(name: &str, codes: &str) -> String {
    if codes.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({codes})")
    }
}

/// Typed angles' code, name, label, other names, code beside and tag: their own name, in
/// every choice, and no other names; made once for each typed stop.
fn typed_shown(t: Typed) -> &'static [String; 6] {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static SHOWN: OnceLock<Mutex<HashMap<Typed, &'static [String; 6]>>> = OnceLock::new();
    let mut shown = SHOWN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    shown.entry(t).or_insert_with(|| {
        let c = Core::Typed(t);
        Box::leak(Box::new([
            c.short_in(Names::Crown),
            c.words_in(Names::Crown),
            c.label_in(Names::Crown),
            String::new(),
            c.short_beside_in(Names::Crown).unwrap_or_default(),
            c.tag_in(Names::Crown),
        ]))
    })
}

impl super::TimegrapherApp {
    /// The position key pressed this frame, alone: never with a modifier
    /// held, nor in the Watches view, nor while a field is being typed in,
    /// nor behind a dialog. The modifiers are the key event's own, as a
    /// shortcut's are: one pressed and let go within a frame is gone from
    /// the frame's by the time it is read. A 45° stop's key turns the card
    /// to 10 ([`super::App::change_position`]).
    pub(super) fn position_keys(&mut self, ctx: &egui::Context) {
        let dialog = ctx.memory(|m| m.top_modal_layer().is_some());
        if self.watches_view.view != super::View::Bench || ctx.wants_keyboard_input() || dialog {
            return;
        }
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.is_none() => Position::of_key(*key),
                _ => None,
            })
        });
        if let Some(p) = pressed.filter(|_| self.position_editable()) {
            if p != self.bench.take.position {
                self.pick_position(p);
            }
        }
    }

    /// Whether the card offers ten: set by its 6 | 10 switch, and always
    /// while it shows a 45° stop, so it never shows one it has no button
    /// for.
    pub(super) fn card_ten(&self) -> bool {
        self.bench.test.ten_positions || self.shown_position().is_half_hour()
    }
}
